const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { test } = require('node:test');
const vm = require('node:vm');

const html = readFileSync(require.resolve('./viewer.html'), 'utf8');
const script = html.match(/<script>([\s\S]*?)<\/script>/)[1]
  .replace(/\nconnect\(\);\s*$/, '\n');

function viewer() {
  const state = { now: 0, starts: [], stops: 0, acks: [], errors: [], warnings: [] };
  const element = { addEventListener() {}, getContext() { return {}; } };
  const audio = {
    state: 'running',
    get currentTime() { return state.now; },
    createBuffer(channels, length, rate) {
      return { duration: length / rate, getChannelData: () => new Float32Array(length) };
    },
    createBufferSource() {
      return {
        connect() {},
        start(time) { state.starts.push({ time, duration: this.buffer.duration }); },
        stop() { state.stops++; },
      };
    },
  };
  const scope = vm.createContext({
    document: { getElementById: () => element, addEventListener() {} },
    window: { addEventListener() {} },
    performance: { now: () => 0 },
    Date: { now: () => 1000000 },
    setInterval() {},
    console: { error: error => state.errors.push(error), warn: error => state.warnings.push(error) },
    WebSocket: { OPEN: 1 },
    btoa: text => Buffer.from(text, 'binary').toString('base64'),
    audio, connection: { readyState: 1, send: type => state.acks.push(type) },
  });
  vm.runInContext(script, scope);
  vm.runInContext('audioEnabled=true;audioContext=audio;socket=connection', scope);
  state.receive = async (duration, age = 120, rate = 8000) => {
    const frames = Math.round(duration * 8000);
    const packet = new ArrayBuffer(13 + frames * 4), view = new DataView(packet);
    view.setUint8(0, 2);
    view.setUint32(1, 1000000 - age, true);
    view.setUint32(9, rate, true);
    scope.packet = packet;
    await vm.runInContext('receive({data:packet})', scope);
  };
  state.metrics = () => ({ ...vm.runInContext(
    '({gaps:audioUnderruns,resets:audioOverruns,stale:audioStale,queued:nextAudio-audioContext.currentTime})',
    scope,
  ) });
  state.rtc = stats => {
    scope.stats = stats;
    return vm.runInContext('rtcSummary(stats)', scope);
  };
  state.base64 = bytes => {
    scope.bytes = bytes;
    return vm.runInContext('toBase64(bytes)', scope);
  };
  state.receiverDelay = receiver => {
    scope.receiver = receiver;
    return vm.runInContext('setReceiverDelay(receiver)', scope);
  };
  return state;
}

test('120 ms-old PCM plays continuously through delayed, bursty arrivals', async () => {
  const player = viewer();
  await player.receive(0.02);
  assert.equal(player.starts[0].time, 0.08);
  for (const arrival of [0.045, 0.081, 0.135, 0.164, 0.206, 0.239, 0.285]) {
    player.now = arrival;
    await player.receive(0.04);
    const [previous, latest] = player.starts.slice(-2);
    assert.ok(Math.abs(latest.time - previous.time - previous.duration) < 1e-9);
    assert.ok(player.metrics().queued <= 0.2);
  }
  assert.equal(player.metrics().gaps, 0);
  assert.equal(player.metrics().resets, 0);
  assert.equal(player.stops, 0);
  assert.equal(player.errors.length, 0);
  assert.equal(player.acks.length, 8);
});

test('underflow refills 80 ms and burst playback never exceeds 200 ms', async () => {
  const player = viewer();
  await player.receive(0.02);
  player.now = 0.15;
  await player.receive(0.04);
  assert.ok(Math.abs(player.starts[1].time - 0.23) < 1e-9);
  assert.equal(player.metrics().gaps, 1);
  await player.receive(0.1);
  assert.equal(player.metrics().resets, 1);
  assert.ok(player.metrics().queued <= 0.2);
  assert.ok(player.stops > 0);
  assert.equal(player.errors.length, 0);
});

test('stale or invalid PCM is acknowledged without scheduling bad audio', async () => {
  const player = viewer();
  await player.receive(0.02, 251);
  assert.equal(player.metrics().stale, 1);
  assert.equal(player.starts.length, 0);
  await player.receive(0.02, 0, 0);
  assert.equal(player.errors.length, 1);
  assert.equal(player.starts.length, 0);
  assert.deepEqual(player.acks, ['a', 'a']);
});

test('WebRTC buffer, decode and loss use recent deltas rather than lifetime averages', () => {
  const player = viewer();
  const video = { id: 'video', type: 'inbound-rtp', kind: 'video', framesPerSecond: 30,
    jitterBufferDelay: 20, jitterBufferEmittedCount: 200, jitterBufferMinimumDelay: 10,
    jitterBufferTargetDelay: 20, totalDecodeTime: 1, framesDecoded: 200,
    packetsReceived: 1000, packetsLost: 100 };
  const report = item => new Map([
    ['video', item],
    ['transport', { type: 'transport', selectedCandidatePairId: 'active' }],
    ['active', { type: 'candidate-pair', currentRoundTripTime: 0.015 }],
    ['unused', { type: 'candidate-pair', currentRoundTripTime: 1 }],
  ]);
  assert.match(player.rtc(report(video)), /buffer n\/a/);
  const text = player.rtc(report({ ...video, jitterBufferDelay: 60, jitterBufferEmittedCount: 300,
    jitterBufferMinimumDelay: 14, jitterBufferTargetDelay: 50, totalDecodeTime: 1.2,
    framesDecoded: 300, packetsReceived: 1099, packetsLost: 101 }));
  assert.match(text, /buffer 400 ms/);
  assert.match(text, /min 40 ms, target 300 ms/);
  assert.match(text, /RTT 15 ms/);
  assert.match(text, /loss 1\.0%/);
  assert.match(text, /decode 2 ms/);
  assert.match(player.rtc(report({ ...video, jitterBufferDelay: undefined })), /buffer n\/a/);
});

test('unsupported receiver hints are explicit and a failed setter does not suppress the other hint', () => {
  const player = viewer();
  assert.equal(player.receiverDelay({}), false);
  const receiver = { playoutDelayHint: 1,
    get jitterBufferTarget() { return 1; },
    set jitterBufferTarget(value) { throw Error('Unsupported target'); } };
  assert.equal(player.receiverDelay(receiver), true);
  assert.equal(receiver.playoutDelayHint, 0);
  assert.equal(player.warnings.length, 1);
});

test('JPEG fallback encodes large frames as base64 data in chunks', () => {
  const player = viewer();
  const bytes = Uint8Array.from({ length: 70000 }, (_, index) => (index * 31) & 255);
  assert.equal(player.base64(bytes.buffer), Buffer.from(bytes).toString('base64'));
});
