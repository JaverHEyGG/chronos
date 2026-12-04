package dev.chronos.adapter;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

public final class HookSpec {
    public final String name;
    public final String description;
    public final List<FieldSpec> context;
    public final ValueType result;

    public HookSpec(String name, String description, List<FieldSpec> context, ValueType result) {
        this.name = name;
        this.description = description;
        this.context = List.copyOf(context);
        this.result = result;
    }

    public Map<String, Object> toMap() {
        Map<String, Object> m = new LinkedHashMap<>();
        m.put("name", name);
        m.put("description", description);
        List<Object> ctx = new ArrayList<>();
        for (FieldSpec f : context) {
            ctx.add(f.toMap());
        }
        m.put("context", ctx);
        m.put("result", result.wire());
        return m;
    }
}
