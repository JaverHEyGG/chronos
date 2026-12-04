package dev.chronos.adapter;

import java.util.LinkedHashMap;
import java.util.Map;

public final class GameInfo {
    public final String id;
    public final String name;
    public final String version;

    public GameInfo(String id, String name, String version) {
        this.id = id;
        this.name = name;
        this.version = version;
    }

    public Map<String, Object> toMap() {
        Map<String, Object> m = new LinkedHashMap<>();
        m.put("id", id);
        m.put("name", name);
        m.put("version", version);
        return m;
    }
}
