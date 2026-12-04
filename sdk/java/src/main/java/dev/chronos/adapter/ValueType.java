package dev.chronos.adapter;

public enum ValueType {
    BOOL("bool"),
    INT("int"),
    FLOAT("float"),
    STRING("string"),
    JSON("json");

    private final String wire;

    ValueType(String wire) {
        this.wire = wire;
    }

    public String wire() {
        return wire;
    }
}
