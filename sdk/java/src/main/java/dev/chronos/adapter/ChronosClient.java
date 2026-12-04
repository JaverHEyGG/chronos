package dev.chronos.adapter;

import java.io.BufferedReader;
import java.io.BufferedWriter;
import java.io.Closeable;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

public final class ChronosClient implements Closeable {
    public static final int PROTOCOL_VERSION = 1;
    public static final String DEFAULT_HOST = "127.0.0.1";
    public static final int DEFAULT_PORT = 47821;
    public static final int DEFAULT_DECIDE_TIMEOUT_MS = 500;

    private final Socket socket;
    private final BufferedReader reader;
    private final BufferedWriter writer;
    private long nextCid = 1;
    private long nextReq = 1;
    private final String sessionId;
    private final String recordingId;

    private ChronosClient(
            Socket socket,
            BufferedReader reader,
            BufferedWriter writer,
            String sessionId,
            String recordingId) {
        this.socket = socket;
        this.reader = reader;
        this.writer = writer;
        this.sessionId = sessionId;
        this.recordingId = recordingId;
    }

    public String sessionId() {
        return sessionId;
    }

    public String recordingId() {
        return recordingId;
    }

    public static ChronosClient connect(
            String host,
            int port,
            GameInfo game,
            AdapterInfo adapter,
            List<String> capabilities,
            List<HookSpec> hooks,
            Long seed) throws IOException {
        return connect(host, port, game, adapter, capabilities, hooks, seed, DEFAULT_DECIDE_TIMEOUT_MS);
    }

    public static ChronosClient connect(
            String host,
            int port,
            GameInfo game,
            AdapterInfo adapter,
            List<String> capabilities,
            List<HookSpec> hooks,
            Long seed,
            int decideTimeoutMs) throws IOException {
        Socket sock = new Socket();
        sock.setTcpNoDelay(true);
        sock.connect(new InetSocketAddress(host, port), 2000);
        sock.setSoTimeout(decideTimeoutMs);

        BufferedReader reader = new BufferedReader(
                new InputStreamReader(sock.getInputStream(), StandardCharsets.UTF_8));
        BufferedWriter writer = new BufferedWriter(
                new OutputStreamWriter(sock.getOutputStream(), StandardCharsets.UTF_8));

        Map<String, Object> hello = new LinkedHashMap<>();
        hello.put("type", "hello");
        hello.put("protocol", PROTOCOL_VERSION);
        hello.put("game", game.toMap());
        hello.put("adapter", adapter.toMap());
        hello.put("capabilities", capabilities);
        List<Object> hookMaps = new ArrayList<>();
        for (HookSpec h : hooks) {
            hookMaps.add(h.toMap());
        }
        hello.put("hooks", hookMaps);
        if (seed != null) {
            hello.put("seed", seed);
        }

        writer.write(Json.stringify(hello));
        writer.newLine();
        writer.flush();

        String respLine = reader.readLine();
        if (respLine == null) {
            sock.close();
            throw new IOException("Chronos closed connection during handshake");
        }
        Map<String, Object> resp = Json.parseObject(respLine);
        String type = (String) resp.get("type");
        if ("welcome".equals(type)) {
            String sid = String.valueOf(resp.get("session_id"));
            Object recObj = resp.get("recording_id");
            String rid = recObj != null ? String.valueOf(recObj) : null;
            return new ChronosClient(sock, reader, writer, sid, rid);
        }
        sock.close();
        if ("error".equals(type)) {
            throw new IOException("Chronos error: " + resp.get("message"));
        }
        throw new IOException("Unexpected response type: " + type);
    }

    public long event(
            EventKind kind,
            String name,
            Map<String, Object> params,
            Object result,
            Long parentCid) throws IOException {
        long cid = nextCid++;
        Map<String, Object> msg = new LinkedHashMap<>();
        msg.put("type", "event");
        msg.put("cid", cid);
        msg.put("kind", kind.wire());
        msg.put("name", name);
        msg.put("params", params != null ? params : Map.of());
        if (result != null) {
            msg.put("result", result);
        }
        if (parentCid != null) {
            msg.put("parent_cid", parentCid);
        }
        sendLine(msg);
        return cid;
    }

    public void snapshot(long afterCid, String label, Object state) throws IOException {
        Map<String, Object> msg = new LinkedHashMap<>();
        msg.put("type", "snapshot");
        msg.put("after_cid", afterCid);
        msg.put("label", label);
        msg.put("state", state);
        sendLine(msg);
    }

    public Object decide(String hook, Map<String, Object> context, Object defaultValue) {
        String reqId = "req-" + (nextReq++);
        Map<String, Object> msg = new LinkedHashMap<>();
        msg.put("type", "decide");
        msg.put("request_id", reqId);
        msg.put("hook", hook);
        msg.put("context", context != null ? context : Map.of());
        msg.put("default", defaultValue);

        try {
            sendLine(msg);
            String line = reader.readLine();
            if (line == null) {
                return defaultValue;
            }
            Map<String, Object> resp = Json.parseObject(line);
            if ("decision".equals(resp.get("type")) && reqId.equals(resp.get("request_id"))) {
                return resp.get("value");
            }
        } catch (IOException | RuntimeException ignored) {
            // Fall back safely to defaultValue on timeout or parse error
        }
        return defaultValue;
    }

    public boolean decideBool(String hook, Map<String, Object> context, boolean defaultValue) {
        Object res = decide(hook, context, defaultValue);
        if (res instanceof Boolean b) {
            return b;
        }
        return defaultValue;
    }

    private void sendLine(Map<String, Object> msg) throws IOException {
        writer.write(Json.stringify(msg));
        writer.newLine();
        writer.flush();
    }

    @Override
    public void close() throws IOException {
        try {
            writer.write("{\"type\":\"bye\"}");
            writer.newLine();
            writer.flush();
        } catch (IOException ignored) {
        }
        socket.close();
    }
}
