package dev.chronos.adapter;

public enum EventKind {
    INPUT("input"),
    ACTION("action"),
    CHECK("check"),
    DECISION("decision"),
    STATE_CHANGE("state_change"),
    PATCH_APPLIED("patch_applied"),
    CHECKPOINT("checkpoint"),
    LOG("log");

    private final String wire;

    EventKind(String wire) {
        this.wire = wire;
    }

    public String wire() {
        return wire;
    }
}
