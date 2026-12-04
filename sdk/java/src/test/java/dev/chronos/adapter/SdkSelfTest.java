package dev.chronos.adapter;

import java.io.BufferedReader;
import java.io.BufferedWriter;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

public final class SdkSelfTest {
    private static void assertTrue(boolean cond, String msg) {
        if (!cond) {
            throw new AssertionError("Assertion failed: " + msg);
        }
    }

    private static Path findFixtures() {
        Path p = Path.of("").toAbsolutePath();
        while (p != null) {
            Path candidate = p.resolve("docs").resolve("protocol-fixtures.jsonl");
            if (Files.isRegularFile(candidate)) {
                return candidate;
            }
            p = p.getParent();
        }
        throw new IllegalStateException("Could not locate docs/protocol-fixtures.jsonl");
    }

    public static void main(String[] args) throws Exception {
        // 1. Validate protocol fixtures parsing & round-trip serialization
        List<String> lines = Files.readAllLines(findFixtures(), StandardCharsets.UTF_8);
        int parsedCount = 0;
        for (String raw : lines) {
            String line = raw.trim();
            if (line.isEmpty()) continue;
            Map<String, Object> obj = Json.parseObject(line);
            assertTrue(obj.containsKey("type"), "fixture missing type");
            String reEncoded = Json.stringify(obj);
            Map<String, Object> reDecoded = Json.parseObject(reEncoded);
            assertTrue(obj.get("type").equals(reDecoded.get("type")), "type mismatch on round-trip");
            parsedCount++;
        }
        assertTrue(parsedCount == 9, "expected 9 fixtures, got " + parsedCount);

        // 2. Round-trip against an in-process ServerSocket
        List<String> serverSeen = new ArrayList<>();
        try (ServerSocket server = new ServerSocket(0, 1, InetAddress.getLoopbackAddress())) {
            int port = server.getLocalPort();
            Thread serverThread = new Thread(() -> {
                try (Socket client = server.accept();
                     BufferedReader r = new BufferedReader(new InputStreamReader(client.getInputStream(), StandardCharsets.UTF_8));
                     BufferedWriter w = new BufferedWriter(new OutputStreamWriter(client.getOutputStream(), StandardCharsets.UTF_8))) {
                    String hello = r.readLine();
                    serverSeen.add(hello);
                    w.write("{\"type\":\"welcome\",\"session_id\":\"s-java\",\"recording_id\":\"r-java\"}");
                    w.newLine();
                    w.flush();

                    String line;
                    while ((line = r.readLine()) != null) {
                        serverSeen.add(line);
                        Map<String, Object> msg = Json.parseObject(line);
                        String type = (String) msg.get("type");
                        if ("decide".equals(type)) {
                            String reqId = (String) msg.get("request_id");
                            w.write("{\"type\":\"decision\",\"request_id\":\"" + reqId + "\",\"value\":true,\"applied\":[]}");
                            w.newLine();
                            w.flush();
                        } else if ("bye".equals(type)) {
                            break;
                        }
                    }
                } catch (Exception e) {
                    throw new RuntimeException(e);
                }
            });
            serverThread.start();

            HookSpec hook = new HookSpec(
                    "chest.can_open",
                    "Can open chest",
                    List.of(new FieldSpec("chest_id", ValueType.STRING, "Chest id")),
                    ValueType.BOOL);

            try (ChronosClient client = ChronosClient.connect(
                    "127.0.0.1",
                    port,
                    new GameInfo("keyhold", "Keyhold", "0.1.0"),
                    new AdapterInfo("java-self-test", "0.1.0"),
                    List.of("events", "snapshots", "decisions"),
                    List.of(hook),
                    7L)) {
                assertTrue("s-java".equals(client.sessionId()), "session id mismatch");
                assertTrue("r-java".equals(client.recordingId()), "recording id mismatch");
                long cid1 = client.event(EventKind.INPUT, "input.command", Map.of("command", "open vault_chest"), null, null);
                long cid2 = client.event(EventKind.ACTION, "chest.interact", Map.of("chest_id", "vault_chest"), null, cid1);
                boolean allowed = client.decideBool("chest.can_open", Map.of("chest_id", "vault_chest"), false);
                assertTrue(allowed, "expected overridden decision true");
                client.snapshot(cid2, "after #1", Map.of("room", "vault"));
            }

            serverThread.join(5000);
        }

        assertTrue(serverSeen.size() == 6, "expected 6 wire lines, got " + serverSeen.size());
        System.out.println("Java SDK self-test passed (" + parsedCount + " fixtures, " + serverSeen.size() + " wire messages).");
    }
}
