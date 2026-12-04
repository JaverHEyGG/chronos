using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using Chronos.Adapter;
using Xunit;

namespace Chronos.Adapter.Tests;

public class ProtocolAndClientTests
{
    private static string FindFixturesPath()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir != null)
        {
            var candidate = Path.Combine(dir.FullName, "docs", "protocol-fixtures.jsonl");
            if (File.Exists(candidate))
            {
                return candidate;
            }
            dir = dir.Parent;
        }
        throw new FileNotFoundException("Could not locate docs/protocol-fixtures.jsonl");
    }

    [Fact]
    public void ProtocolFixturesParseAndHaveValidTypes()
    {
        var path = FindFixturesPath();
        var lines = File.ReadAllLines(path).Where(l => !string.IsNullOrWhiteSpace(l)).ToList();
        Assert.Equal(9, lines.Count);

        var types = new List<string>();
        foreach (var line in lines)
        {
            using var doc = JsonDocument.Parse(line);
            var t = doc.RootElement.GetProperty("type").GetString();
            Assert.NotNull(t);
            types.Add(t!);
        }

        Assert.Contains("hello", types);
        Assert.Contains("welcome", types);
        Assert.Contains("decide", types);
        Assert.Contains("decision", types);
        Assert.Contains("bye", types);
    }

    [Fact]
    public async Task ClientRoundTripWithFakeServer()
    {
        var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        var port = ((IPEndPoint)listener.LocalEndpoint).Port;

        var received = new List<string>();
        var serverTask = Task.Run(async () =>
        {
            using var client = await listener.AcceptTcpClientAsync();
            using var stream = client.GetStream();
            using var reader = new StreamReader(stream, Encoding.UTF8);
            await using var writer = new StreamWriter(stream, new UTF8Encoding(false)) { AutoFlush = true };

            var helloLine = await reader.ReadLineAsync();
            Assert.NotNull(helloLine);
            received.Add(helloLine!);
            await writer.WriteLineAsync("{\"type\":\"welcome\",\"session_id\":\"s-1\",\"recording_id\":\"r-1\"}");

            while (true)
            {
                var line = await reader.ReadLineAsync();
                if (line == null) break;
                received.Add(line);
                using var doc = JsonDocument.Parse(line);
                var msgType = doc.RootElement.GetProperty("type").GetString();
                if (msgType == "decide")
                {
                    var reqId = doc.RootElement.GetProperty("request_id").GetString();
                    await writer.WriteLineAsync(
                        $"{{\"type\":\"decision\",\"request_id\":\"{reqId}\",\"value\":true,\"applied\":[{{\"patch_id\":\"p1\",\"patch_name\":\"Bypass\",\"before\":false,\"after\":true}}]}}");
                }
                else if (msgType == "bye")
                {
                    break;
                }
            }
        });

        var hello = new HelloConfig(
            new GameInfo("keyhold", "Keyhold", "0.1.0"),
            new AdapterInfo("csharp-test", "0.1.0"),
            new[] { "events", "snapshots", "decisions" },
            new[]
            {
                new HookSpec(
                    "chest.can_open",
                    "Can open chest",
                    new[] { new FieldSpec("chest_id", ValueTypes.String, "Chest id") },
                    ValueTypes.Bool)
            },
            7
        );

        using (var client = ChronosClient.Connect("127.0.0.1", port, hello))
        {
            Assert.Equal("s-1", client.SessionId);
            Assert.Equal("r-1", client.RecordingId);

            var cid1 = client.EmitEvent(EventKinds.Input, "input.command", new Dictionary<string, object?> { ["command"] = "open vault_chest" });
            var cid2 = client.EmitEvent(EventKinds.Action, "chest.interact", new Dictionary<string, object?> { ["chest_id"] = "vault_chest" }, null, cid1);

            var allowed = client.DecideBool("chest.can_open", new Dictionary<string, object?> { ["chest_id"] = "vault_chest", ["has_key"] = false }, false);
            Assert.True(allowed);

            client.Snapshot(cid2, "after #1", new { room = "vault" });
            client.Close();
        }

        await serverTask.WaitAsync(TimeSpan.FromSeconds(5));
        listener.Stop();

        Assert.Equal(6, received.Count); // hello, 2 events, decide, snapshot, bye
    }
}
