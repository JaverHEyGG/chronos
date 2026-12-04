using System.Text.Json;
using System.Text.Json.Serialization;

namespace Chronos.Adapter;

public static class ProtocolConstants
{
    public const int ProtocolVersion = 1;
    public const string DefaultAddress = "127.0.0.1";
    public const int DefaultPort = 47821;
}

public static class EventKinds
{
    public const string Input = "input";
    public const string Action = "action";
    public const string Check = "check";
    public const string Decision = "decision";
    public const string StateChange = "state_change";
    public const string PatchApplied = "patch_applied";
    public const string Checkpoint = "checkpoint";
    public const string Log = "log";
}

public static class ValueTypes
{
    public const string Bool = "bool";
    public const string Int = "int";
    public const string Float = "float";
    public const string String = "string";
    public const string Json = "json";
}

public sealed record GameInfo(
    [property: JsonPropertyName("id")] string Id,
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("version")] string Version
);

public sealed record AdapterInfo(
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("version")] string Version
);

public sealed record FieldSpec(
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("ty")] string Ty,
    [property: JsonPropertyName("description")] string Description
);

public sealed record HookSpec(
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("description")] string Description,
    [property: JsonPropertyName("context")] IReadOnlyList<FieldSpec> Context,
    [property: JsonPropertyName("result")] string Result,
    [property: JsonPropertyName("game_id")] string? GameId = null
);

public sealed record HelloConfig(
    GameInfo Game,
    AdapterInfo Adapter,
    IReadOnlyList<string> Capabilities,
    IReadOnlyList<HookSpec> Hooks,
    ulong? Seed = null
);

public sealed record PatchApplication(
    [property: JsonPropertyName("patch_id")] string PatchId,
    [property: JsonPropertyName("patch_name")] string PatchName,
    [property: JsonPropertyName("before")] JsonElement Before,
    [property: JsonPropertyName("after")] JsonElement After
);

public sealed record DecisionResult(
    JsonElement Value,
    IReadOnlyList<PatchApplication> Applied
);
