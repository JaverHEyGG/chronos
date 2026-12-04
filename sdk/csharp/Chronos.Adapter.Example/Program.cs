using Chronos.Adapter;

var host = args.Length > 0 ? args[0] : ProtocolConstants.DefaultAddress;
var port = args.Length > 1 && int.TryParse(args[1], out var p) ? p : ProtocolConstants.DefaultPort;

var hello = new HelloConfig(
    new GameInfo("keyhold", "Keyhold (C# Probe)", "0.1.0"),
    new AdapterInfo("chronos-csharp-example", "0.1.0"),
    new[] { "events", "snapshots", "decisions" },
    new[]
    {
        new HookSpec(
            "chest.can_open",
            "Whether a chest can be opened",
            new[]
            {
                new FieldSpec("chest_id", ValueTypes.String, "Chest id"),
                new FieldSpec("has_key", ValueTypes.Bool, "Has key"),
                new FieldSpec("required_key", ValueTypes.String, "Required key"),
                new FieldSpec("player_room", ValueTypes.String, "Current room")
            },
            ValueTypes.Bool)
    },
    7
);

using var client = ChronosClient.Connect(host, port, hello);
Console.WriteLine($"Connected: session={client.SessionId} recording={client.RecordingId}");

var inputCid = client.EmitEvent(EventKinds.Input, "input.command", new Dictionary<string, object?> { ["command"] = "open vault_chest" });
var actionCid = client.EmitEvent(EventKinds.Action, "chest.interact", new Dictionary<string, object?> { ["chest_id"] = "vault_chest" }, null, inputCid);
client.EmitEvent(EventKinds.Check, "inventory.check", new Dictionary<string, object?> { ["item"] = "brass_key" }, new { has = false }, actionCid);

var canOpen = client.DecideBool("chest.can_open", new Dictionary<string, object?>
{
    ["chest_id"] = "vault_chest",
    ["required_key"] = "brass_key",
    ["has_key"] = false,
    ["player_room"] = "vault"
}, false);

if (canOpen)
{
    var openedCid = client.EmitEvent(EventKinds.StateChange, "chest.opened", new Dictionary<string, object?> { ["chest_id"] = "vault_chest" }, new { opened = true }, actionCid);
    client.Snapshot(openedCid, "after #1: open vault_chest", new { room = "vault", chest_opened = true });
    Console.WriteLine("Result: vault_chest opened!");
}
else
{
    var deniedCid = client.EmitEvent(EventKinds.Action, "chest.open_denied", new Dictionary<string, object?> { ["chest_id"] = "vault_chest", ["reason"] = "missing_key" }, new { opened = false }, actionCid);
    client.Snapshot(deniedCid, "after #1: open vault_chest", new { room = "vault", chest_opened = false });
    Console.WriteLine("Result: vault_chest denied (missing key).");
}

client.Close();
