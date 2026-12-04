using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Chronos.Adapter;

public sealed class ChronosClient : IDisposable
{
    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull
    };

    private readonly TcpClient _tcp;
    private readonly StreamReader _reader;
    private readonly StreamWriter _writer;
    private ulong _nextCid = 1;
    private ulong _nextReq = 1;
    private bool _disposed;

    public string SessionId { get; }
    public string? RecordingId { get; }

    private ChronosClient(TcpClient tcp, StreamReader reader, StreamWriter writer, string sessionId, string? recordingId)
    {
        _tcp = tcp;
        _reader = reader;
        _writer = writer;
        SessionId = sessionId;
        RecordingId = recordingId;
    }

    public static ChronosClient Connect(string host, int port, HelloConfig hello, int decideTimeoutMs = 500)
    {
        var tcp = new TcpClient();
        tcp.NoDelay = true;
        tcp.Connect(host, port);
        tcp.ReceiveTimeout = decideTimeoutMs;
        tcp.SendTimeout = 2000;

        var stream = tcp.GetStream();
        var reader = new StreamReader(stream, Encoding.UTF8, detectEncodingFromByteOrderMarks: false, leaveOpen: true);
        var writer = new StreamWriter(stream, new UTF8Encoding(false), leaveOpen: true) { AutoFlush = true };

        var helloPayload = new
        {
            type = "hello",
            protocol = ProtocolConstants.ProtocolVersion,
            game = hello.Game,
            adapter = hello.Adapter,
            capabilities = hello.Capabilities,
            hooks = hello.Hooks,
            seed = hello.Seed
        };

        writer.WriteLine(JsonSerializer.Serialize(helloPayload, JsonOptions));
        var line = reader.ReadLine() ?? throw new IOException("Chronos server closed connection during handshake");
        using var doc = JsonDocument.Parse(line);
        var root = doc.RootElement;
        var msgType = root.GetProperty("type").GetString();
        if (msgType == "welcome")
        {
            var sessionId = root.GetProperty("session_id").GetString() ?? "";
            string? recId = root.TryGetProperty("recording_id", out var rProp) && rProp.ValueKind == JsonValueKind.String
                ? rProp.GetString()
                : null;
            return new ChronosClient(tcp, reader, writer, sessionId, recId);
        }
        if (msgType == "error")
        {
            var err = root.TryGetProperty("message", out var mProp) ? mProp.GetString() : "unknown error";
            tcp.Dispose();
            throw new InvalidOperationException($"Chronos server rejected hello: {err}");
        }
        tcp.Dispose();
        throw new InvalidOperationException($"Unexpected response type: {msgType}");
    }

    public ulong EmitEvent(
        string kind,
        string name,
        IReadOnlyDictionary<string, object?>? parameters = null,
        object? result = null,
        ulong? parentCid = null)
    {
        var cid = _nextCid++;
        var payload = new
        {
            type = "event",
            cid,
            kind,
            name,
            @params = parameters ?? new Dictionary<string, object?>(),
            result,
            parent_cid = parentCid
        };
        _writer.WriteLine(JsonSerializer.Serialize(payload, JsonOptions));
        return cid;
    }

    public void Snapshot(ulong afterCid, string label, object state)
    {
        var payload = new
        {
            type = "snapshot",
            after_cid = afterCid,
            label,
            state
        };
        _writer.WriteLine(JsonSerializer.Serialize(payload, JsonOptions));
    }

    public DecisionResult Decide(
        string hook,
        IReadOnlyDictionary<string, object?> context,
        JsonElement defaultValue)
    {
        var reqId = $"req-{_nextReq++}";
        var payload = new
        {
            type = "decide",
            request_id = reqId,
            hook,
            context,
            @default = defaultValue
        };

        try
        {
            _writer.WriteLine(JsonSerializer.Serialize(payload, JsonOptions));
            var line = _reader.ReadLine();
            if (string.IsNullOrEmpty(line))
            {
                return new DecisionResult(defaultValue, Array.Empty<PatchApplication>());
            }

            using var doc = JsonDocument.Parse(line);
            var root = doc.RootElement;
            if (root.TryGetProperty("type", out var tProp) &&
                tProp.GetString() == "decision" &&
                root.TryGetProperty("request_id", out var idProp) &&
                idProp.GetString() == reqId)
            {
                var val = root.GetProperty("value").Clone();
                var applied = root.TryGetProperty("applied", out var appProp)
                    ? JsonSerializer.Deserialize<List<PatchApplication>>(appProp.GetRawText(), JsonOptions) ?? new List<PatchApplication>()
                    : new List<PatchApplication>();
                return new DecisionResult(val, applied);
            }
        }
        catch (IOException)
        {
            // Timeout or connection interruption: fall back safely to game default
        }
        catch (JsonException)
        {
        }

        return new DecisionResult(defaultValue, Array.Empty<PatchApplication>());
    }

    public bool DecideBool(string hook, IReadOnlyDictionary<string, object?> context, bool defaultValue)
    {
        using var doc = JsonDocument.Parse(defaultValue ? "true" : "false");
        var res = Decide(hook, context, doc.RootElement.Clone());
        return res.Value.ValueKind == JsonValueKind.True ||
               (res.Value.ValueKind != JsonValueKind.False && defaultValue);
    }

    public void Close()
    {
        if (_disposed) return;
        try
        {
            _writer.WriteLine("{\"type\":\"bye\"}");
        }
        catch
        {
        }
        Dispose();
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _writer.Dispose();
        _reader.Dispose();
        _tcp.Dispose();
    }
}
