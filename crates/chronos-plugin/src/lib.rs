use std::path::{Path, PathBuf};

use chronos_protocol::{Event, PluginAnnotation, PluginManifest};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use wasmtime::{
    Caller, Config, Engine as WasmEngine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder,
    TypedFunc, ValType,
};

pub const SUPPORTED_API_VERSION: u32 = 1;
pub const MAX_WASM_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_MEMORY_BYTES: usize = 32 * 1024 * 1024;
pub const FUEL_PER_CALL: u64 = 10_000_000;

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("validation error: {0}")]
    Validation(String),
    #[error("wasm runtime error: {0}")]
    Wasm(String),
}

pub type Result<T> = std::result::Result<T, PluginError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredPlugin {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api_version: u32,
    pub description: String,
    pub sha256: String,
    pub source_dir: PathBuf,
    pub valid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginRunReport {
    pub plugin_id: String,
    pub ok: bool,
    pub annotations: Vec<PluginAnnotation>,
    pub logs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PluginOutputPayload {
    #[serde(default)]
    annotations: Vec<PluginAnnotation>,
}

struct HostState {
    limits: StoreLimits,
    logs: Vec<String>,
}

struct LoadedPlugin {
    info: DiscoveredPlugin,
    wasm_bytes: Vec<u8>,
}

pub struct PluginHost {
    wasm_engine: WasmEngine,
    search_paths: Vec<PathBuf>,
    plugins: Vec<LoadedPlugin>,
}

impl PluginHost {
    pub fn new(search_paths: Vec<PathBuf>) -> Result<Self> {
        let mut cfg = Config::new();
        cfg.consume_fuel(true);
        let wasm_engine = WasmEngine::new(&cfg).map_err(|e| PluginError::Wasm(e.to_string()))?;
        let mut host = Self {
            wasm_engine,
            search_paths,
            plugins: Vec::new(),
        };
        host.reload();
        Ok(host)
    }

    pub fn search_paths(&self) -> &[PathBuf] {
        &self.search_paths
    }

    pub fn reload(&mut self) -> Vec<DiscoveredPlugin> {
        self.plugins.clear();
        let mut seen_ids = std::collections::HashSet::new();

        let mut paths = self.search_paths.clone();
        if let Ok(env_paths) = std::env::var("CHRONOS_PLUGIN_PATH") {
            for p in std::env::split_paths(&env_paths) {
                if !p.as_os_str().is_empty() {
                    paths.push(p);
                }
            }
        }

        for root in paths {
            if !root.is_dir() {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&root) else {
                continue;
            };
            for entry in entries.flatten() {
                let dir = entry.path();
                if !dir.is_dir() {
                    continue;
                }
                let manifest_path = dir.join("plugin.json");
                if !manifest_path.is_file() {
                    continue;
                }
                let loaded = self.load_from_dir(&dir, &manifest_path);
                if !loaded.info.id.is_empty() && !seen_ids.insert(loaded.info.id.clone()) {
                    continue;
                }
                self.plugins.push(loaded);
            }
        }

        self.list()
    }

    pub fn list(&self) -> Vec<DiscoveredPlugin> {
        self.plugins.iter().map(|p| p.info.clone()).collect()
    }

    fn load_from_dir(&self, dir: &Path, manifest_path: &Path) -> LoadedPlugin {
        let fallback_id = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown")
            .to_string();

        let raw_manifest = match std::fs::read_to_string(manifest_path) {
            Ok(s) => s,
            Err(e) => {
                return LoadedPlugin {
                    info: invalid_info(fallback_id, dir, format!("cannot read plugin.json: {e}")),
                    wasm_bytes: Vec::new(),
                };
            }
        };

        let manifest: PluginManifest =
            match serde_json::from_str(raw_manifest.trim_start_matches('\u{feff}')) {
                Ok(m) => m,
                Err(e) => {
                    return LoadedPlugin {
                        info: invalid_info(fallback_id, dir, format!("invalid plugin.json: {e}")),
                        wasm_bytes: Vec::new(),
                    };
                }
            };

        let wasm_path = dir.join(&manifest.entry);
        let wasm_bytes = match std::fs::read(&wasm_path) {
            Ok(b) => b,
            Err(e) => {
                return LoadedPlugin {
                    info: DiscoveredPlugin {
                        id: manifest.id,
                        name: manifest.name,
                        version: manifest.version,
                        api_version: manifest.api_version,
                        description: manifest.description,
                        sha256: manifest.sha256,
                        source_dir: dir.to_path_buf(),
                        valid: false,
                        error: Some(format!("cannot read entry '{}': {e}", manifest.entry)),
                    },
                    wasm_bytes: Vec::new(),
                };
            }
        };

        match self.validate_manifest_and_wasm(&manifest, &wasm_bytes) {
            Ok(()) => LoadedPlugin {
                info: DiscoveredPlugin {
                    id: manifest.id,
                    name: manifest.name,
                    version: manifest.version,
                    api_version: manifest.api_version,
                    description: manifest.description,
                    sha256: manifest.sha256,
                    source_dir: dir.to_path_buf(),
                    valid: true,
                    error: None,
                },
                wasm_bytes,
            },
            Err(e) => LoadedPlugin {
                info: DiscoveredPlugin {
                    id: manifest.id,
                    name: manifest.name,
                    version: manifest.version,
                    api_version: manifest.api_version,
                    description: manifest.description,
                    sha256: manifest.sha256,
                    source_dir: dir.to_path_buf(),
                    valid: false,
                    error: Some(e.to_string()),
                },
                wasm_bytes: Vec::new(),
            },
        }
    }

    pub fn validate_manifest_and_wasm(
        &self,
        manifest: &PluginManifest,
        wasm_bytes: &[u8],
    ) -> Result<()> {
        let id_re = Regex::new(r"^[a-z0-9][a-z0-9-]{1,63}$").unwrap();
        if !id_re.is_match(&manifest.id) {
            return Err(PluginError::Validation(format!(
                "invalid plugin id '{}': must match ^[a-z0-9][a-z0-9-]{{1,63}}$",
                manifest.id
            )));
        }
        if manifest.api_version != SUPPORTED_API_VERSION {
            return Err(PluginError::Validation(format!(
                "unsupported api_version {}; expected {}",
                manifest.api_version, SUPPORTED_API_VERSION
            )));
        }
        if wasm_bytes.len() > MAX_WASM_BYTES {
            return Err(PluginError::Validation(format!(
                "wasm exceeds {} byte limit ({} bytes)",
                MAX_WASM_BYTES,
                wasm_bytes.len()
            )));
        }

        let actual_sha = hex::encode(Sha256::digest(wasm_bytes));
        if !actual_sha.eq_ignore_ascii_case(manifest.sha256.trim()) {
            return Err(PluginError::Validation(format!(
                "sha256 mismatch: manifest has {}, actual {}",
                manifest.sha256, actual_sha
            )));
        }

        let module = Module::new(&self.wasm_engine, wasm_bytes)
            .map_err(|e| PluginError::Validation(format!("invalid wasm module: {e}")))?;

        // Check import whitelist: only chronos.log(i32, i32) -> ()
        for imp in module.imports() {
            if imp.module() != "chronos" || imp.name() != "log" {
                return Err(PluginError::Validation(format!(
                    "disallowed import '{}.{}': only 'chronos.log' is permitted",
                    imp.module(),
                    imp.name()
                )));
            }
            let imp_ty = imp.ty();
            let Some(ft) = imp_ty.func() else {
                return Err(PluginError::Validation(
                    "chronos.log must be a function".into(),
                ));
            };
            let params: Vec<ValType> = ft.params().collect();
            if !(params.len() == 2
                && matches!(params[0], ValType::I32)
                && matches!(params[1], ValType::I32)
                && ft.results().len() == 0)
            {
                return Err(PluginError::Validation(
                    "chronos.log signature must be (i32, i32) -> ()".into(),
                ));
            }
        }

        // Check required exports: memory, chronos_alloc(i32)->i32, chronos_on_event(i32,i32)->i64
        let mut has_memory = false;
        let mut has_alloc = false;
        let mut has_on_event = false;
        for exp in module.exports() {
            match exp.name() {
                "memory" => {
                    if exp.ty().memory().is_some() {
                        has_memory = true;
                    }
                }
                "chronos_alloc" => {
                    if let Some(ft) = exp.ty().func() {
                        let p: Vec<ValType> = ft.params().collect();
                        let r: Vec<ValType> = ft.results().collect();
                        if p.len() == 1
                            && matches!(p[0], ValType::I32)
                            && r.len() == 1
                            && matches!(r[0], ValType::I32)
                        {
                            has_alloc = true;
                        }
                    }
                }
                "chronos_on_event" => {
                    if let Some(ft) = exp.ty().func() {
                        let p: Vec<ValType> = ft.params().collect();
                        let r: Vec<ValType> = ft.results().collect();
                        if p.len() == 2
                            && matches!(p[0], ValType::I32)
                            && matches!(p[1], ValType::I32)
                            && r.len() == 1
                            && matches!(r[0], ValType::I64)
                        {
                            has_on_event = true;
                        }
                    }
                }
                "chronos_finish" => {
                    if let Some(ft) = exp.ty().func() {
                        let r: Vec<ValType> = ft.results().collect();
                        if ft.params().len() != 0 || r.len() != 1 || !matches!(r[0], ValType::I64) {
                            return Err(PluginError::Validation(
                                "chronos_finish signature must be () -> i64".into(),
                            ));
                        }
                    }
                }
                _ => {}
            }
        }

        if !has_memory || !has_alloc || !has_on_event {
            return Err(PluginError::Validation(
                "missing required exports (memory, chronos_alloc, chronos_on_event)".into(),
            ));
        }

        Ok(())
    }

    pub fn run_loaded(&self, plugin_id: &str, events: &[Event]) -> PluginRunReport {
        let Some(loaded) = self.plugins.iter().find(|p| p.info.id == plugin_id) else {
            return PluginRunReport {
                plugin_id: plugin_id.to_string(),
                ok: false,
                annotations: Vec::new(),
                logs: Vec::new(),
                error: Some(format!("plugin '{plugin_id}' not found")),
            };
        };
        if !loaded.info.valid {
            return PluginRunReport {
                plugin_id: plugin_id.to_string(),
                ok: false,
                annotations: Vec::new(),
                logs: Vec::new(),
                error: loaded.info.error.clone(),
            };
        }
        self.execute_bytes(plugin_id, &loaded.wasm_bytes, events)
    }

    /// Execute raw validated wasm bytes in an isolated Store (useful for tests as well).
    pub fn execute_bytes(
        &self,
        plugin_id: &str,
        wasm_bytes: &[u8],
        events: &[Event],
    ) -> PluginRunReport {
        match self.execute_bytes_inner(wasm_bytes, events) {
            Ok((annotations, logs)) => PluginRunReport {
                plugin_id: plugin_id.to_string(),
                ok: true,
                annotations,
                logs,
                error: None,
            },
            Err(e) => PluginRunReport {
                plugin_id: plugin_id.to_string(),
                ok: false,
                annotations: Vec::new(),
                logs: Vec::new(),
                error: Some(e.to_string()),
            },
        }
    }

    fn execute_bytes_inner(
        &self,
        wasm_bytes: &[u8],
        events: &[Event],
    ) -> Result<(Vec<PluginAnnotation>, Vec<String>)> {
        let module = Module::new(&self.wasm_engine, wasm_bytes)
            .map_err(|e| PluginError::Wasm(e.to_string()))?;

        let limits = StoreLimitsBuilder::new()
            .memory_size(MAX_MEMORY_BYTES)
            .build();
        let mut store = Store::new(
            &self.wasm_engine,
            HostState {
                limits,
                logs: Vec::new(),
            },
        );
        store.limiter(|s| &mut s.limits);

        let mut linker = Linker::new(&self.wasm_engine);
        linker
            .func_wrap(
                "chronos",
                "log",
                |mut caller: Caller<'_, HostState>, ptr: i32, len: i32| {
                    if ptr < 0 || !(0..=64 * 1024).contains(&len) {
                        return;
                    }
                    if let Some(mem) = caller.get_export("memory").and_then(|e| e.into_memory()) {
                        let start = ptr as usize;
                        let end = start.saturating_add(len as usize);
                        let data = mem.data(&caller);
                        if end <= data.len() {
                            let msg = String::from_utf8_lossy(&data[start..end]).to_string();
                            caller.data_mut().logs.push(msg);
                        }
                    }
                },
            )
            .map_err(|e| PluginError::Wasm(e.to_string()))?;

        store
            .set_fuel(FUEL_PER_CALL)
            .map_err(|e| PluginError::Wasm(format!("{e:#}")))?;
        let instance = linker
            .instantiate(&mut store, &module)
            .map_err(|e| PluginError::Wasm(format!("{e:#}")))?;

        let memory = instance
            .get_memory(&mut store, "memory")
            .ok_or_else(|| PluginError::Wasm("missing memory export".into()))?;
        let alloc: TypedFunc<i32, i32> = instance
            .get_typed_func(&mut store, "chronos_alloc")
            .map_err(|e| PluginError::Wasm(format!("{e:#}")))?;
        let on_event: TypedFunc<(i32, i32), i64> = instance
            .get_typed_func(&mut store, "chronos_on_event")
            .map_err(|e| PluginError::Wasm(format!("{e:#}")))?;
        let finish_fn: Option<TypedFunc<(), i64>> =
            instance.get_typed_func(&mut store, "chronos_finish").ok();

        let mut all_annotations = Vec::new();
        for ev in events {
            let json = serde_json::to_vec(ev)?;
            store
                .set_fuel(FUEL_PER_CALL)
                .map_err(|e| PluginError::Wasm(format!("{e:#}")))?;
            let ptr = alloc
                .call(&mut store, json.len() as i32)
                .map_err(|e| PluginError::Wasm(format!("{e:#}")))?;
            if ptr < 0 {
                return Err(PluginError::Wasm(
                    "chronos_alloc returned negative pointer".into(),
                ));
            }
            memory
                .write(&mut store, ptr as usize, &json)
                .map_err(|e| PluginError::Wasm(format!("{e:#}")))?;
            let packed = on_event
                .call(&mut store, (ptr, json.len() as i32))
                .map_err(|e| PluginError::Wasm(format!("{e:#}")))?;
            let mut anns = read_packed_annotations(&memory, &store, packed)?;
            all_annotations.append(&mut anns);
        }

        if let Some(fin) = finish_fn {
            store
                .set_fuel(FUEL_PER_CALL)
                .map_err(|e| PluginError::Wasm(format!("{e:#}")))?;
            let packed = fin
                .call(&mut store, ())
                .map_err(|e| PluginError::Wasm(format!("{e:#}")))?;
            let mut anns = read_packed_annotations(&memory, &store, packed)?;
            all_annotations.append(&mut anns);
        }

        let logs = store.into_data().logs;
        Ok((all_annotations, logs))
    }
}

fn read_packed_annotations(
    memory: &wasmtime::Memory,
    store: &Store<HostState>,
    packed: i64,
) -> Result<Vec<PluginAnnotation>> {
    if packed == 0 {
        return Ok(Vec::new());
    }
    let u = packed as u64;
    let ptr = (u >> 32) as usize;
    let len = (u & 0xFFFF_FFFF) as usize;
    if len == 0 {
        return Ok(Vec::new());
    }
    if len > 4 * 1024 * 1024 {
        return Err(PluginError::Wasm("plugin output exceeds 4 MiB".into()));
    }
    let data = memory.data(store);
    let end = ptr
        .checked_add(len)
        .ok_or_else(|| PluginError::Wasm("output pointer overflow".into()))?;
    if end > data.len() {
        return Err(PluginError::Wasm(
            "output slice out of memory bounds".into(),
        ));
    }
    let payload: PluginOutputPayload = serde_json::from_slice(&data[ptr..end])?;
    Ok(payload.annotations)
}

fn invalid_info(id: String, dir: &Path, err: String) -> DiscoveredPlugin {
    DiscoveredPlugin {
        id,
        name: String::new(),
        version: String::new(),
        api_version: 0,
        description: String::new(),
        sha256: String::new(),
        source_dir: dir.to_path_buf(),
        valid: false,
        error: Some(err),
    }
}
