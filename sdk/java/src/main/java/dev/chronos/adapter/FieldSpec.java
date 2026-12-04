package dev.chronos.adapter;

import java.util.LinkedHashMap;
import java.util.Map;

public final class FieldSpec {
    public final String name;
    public final ValueType ty;
    public final String description;

    public FieldSpec(String name, ValueType ty, String description) {
        this.name = name;
        this.ty = ty;
        this.description = description;
    }

    public Map<String, Object> toMap() {
        Map<String, Object> m = new LinkedHashMap<>();
        m.put("name", name);
        m.put("ty", ty.wire());
        m.put("description", description);
        return m;
    }
}
