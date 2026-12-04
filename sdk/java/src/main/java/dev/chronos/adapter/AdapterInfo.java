package dev.chronos.adapter;

import java.util.LinkedHashMap;
import java.util.Map;

public final class AdapterInfo {
    public final String name;
    public final String version;

    public AdapterInfo(String name, String version) {
        this.name = name;
        this.version = version;
    }

    public Map<String, Object> toMap() {
        Map<String, Object> m = new LinkedHashMap<>();
        m.put("name", name);
        m.put("version", version);
        return m;
    }
}
