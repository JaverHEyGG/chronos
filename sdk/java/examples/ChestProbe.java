import dev.chronos.adapter.*;
import java.util.List;
import java.util.Map;

public final class ChestProbe {
    public static void main(String[] args) throws Exception {
        String host = args.length > 0 ? args[0] : ChronosClient.DEFAULT_HOST;
        int port = args.length > 1 ? Integer.parseInt(args[1]) : ChronosClient.DEFAULT_PORT;

        HookSpec hook = new HookSpec(
                "chest.can_open",
                "Whether a chest can be opened",
                List.of(
                        new FieldSpec("chest_id", ValueType.STRING, "Chest identifier"),
                        new FieldSpec("has_key", ValueType.BOOL, "Whether player has key"),
                        new FieldSpec("required_key", ValueType.STRING, "Required key item"),
                        new FieldSpec("player_room", ValueType.STRING, "Player room")
                ),
                ValueType.BOOL);

        try (ChronosClient client = ChronosClient.connect(
                host,
                port,
                new GameInfo("keyhold", "Keyhold (Java Probe)", "0.1.0"),
                new AdapterInfo("chronos-java-example", "0.1.0"),
                List.of("events", "snapshots", "decisions"),
                List.of(hook),
                7L)) {
            long inputCid = client.event(EventKind.INPUT, "input.command", Map.of("command", "open vault_chest"), null, null);
            long actionCid = client.event(EventKind.ACTION, "chest.interact", Map.of("chest_id", "vault_chest"), null, inputCid);
            client.event(EventKind.CHECK, "inventory.check", Map.of("item", "brass_key"), Map.of("has", false), actionCid);

            boolean canOpen = client.decideBool(
                    "chest.can_open",
                    Map.of(
                            "chest_id", "vault_chest",
                            "required_key", "brass_key",
                            "has_key", false,
                            "player_room", "vault"),
                    false);
            if (canOpen) {
                long openedCid = client.event(EventKind.STATE_CHANGE, "chest.opened", Map.of("chest_id", "vault_chest"), Map.of("opened", true), actionCid);
                client.snapshot(openedCid, "after #1: open vault_chest", Map.of("room", "vault", "chest_opened", true));
                System.out.println("Result: vault_chest opened!");
            } else {
                long deniedCid = client.event(EventKind.ACTION, "chest.open_denied", Map.of("chest_id", "vault_chest", "reason", "missing_key"), Map.of("opened", false), actionCid);
                client.snapshot(deniedCid, "after #1: open vault_chest", Map.of("room", "vault", "chest_opened", false));
                System.out.println("Result: vault_chest denied (missing key).");
            }
        }
    }
}
