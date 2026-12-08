// Gives the audio backend's buffers more lead (docs/audio.md, "Stalls on
// the web"). Run once, before the backend opens its output.
//
// cpal's WebAudio host keeps two buffers of one period each in flight. When
// a buffer *ends* its `ended` event refills it, so at that moment exactly
// one more period is queued: a main-thread stall longer than a period (a
// slow frame, a recompile, a GC pause) runs the queue dry and the audio
// breaks up. Here the refill is triggered `early` periods before the end
// instead, by a timer set when the buffer is scheduled (the real `ended`
// stays as a fallback, whichever comes first wins), so 1 + `early` periods
// are queued when it runs.
//
// The backend reuses one `AudioBuffer` per worker and rewrites it on every
// refill, which now happens while that buffer is still playing, so each
// source plays a snapshot of it taken when it is attached (from a small
// ring of buffers, so nothing is allocated per period).
(function (early) {
  var Src = window.AudioBufferSourceNode;
  if (!Src || Src.prototype.__gqEarly) return;
  var proto = Src.prototype;
  proto.__gqEarly = true;
  var RING = 4;
  var rings = new WeakMap();
  var listeners = new WeakMap();

  var bufferDesc = Object.getOwnPropertyDescriptor(proto, 'buffer');
  if (bufferDesc && bufferDesc.set) {
    Object.defineProperty(proto, 'buffer', {
      configurable: true,
      enumerable: bufferDesc.enumerable,
      get: bufferDesc.get,
      set: function (buf) {
        var snap = buf;
        try {
          if (buf) {
            var ring = rings.get(buf);
            if (!ring) rings.set(buf, (ring = { i: 0, bufs: [] }));
            snap = ring.bufs[ring.i];
            if (!snap) {
              snap = this.context.createBuffer(buf.numberOfChannels, buf.length, buf.sampleRate);
              ring.bufs[ring.i] = snap;
            }
            ring.i = (ring.i + 1) % RING;
            for (var c = 0; c < buf.numberOfChannels; c++) snap.copyToChannel(buf.getChannelData(c), c);
          }
        } catch (e) {
          snap = buf;
        }
        bufferDesc.set.call(this, snap);
      },
    });
  }

  var add = proto.addEventListener;
  proto.addEventListener = function (type, fn, opts) {
    if (type !== 'ended' || typeof fn !== 'function') return add.call(this, type, fn, opts);
    var fired = false;
    var self = this;
    var once = function (ev) {
      if (fired) return;
      fired = true;
      return fn.call(self, ev);
    };
    listeners.set(this, once);
    return add.call(this, type, once, opts);
  };

  var start = proto.start;
  proto.start = function (when) {
    var r = start.apply(this, arguments);
    var once = listeners.get(this);
    var buf = this.buffer;
    if (once && buf && early > 0) {
      var period = buf.length / buf.sampleRate;
      var lead = Math.min(early, 1) * period;
      var wait = (when || 0) - this.context.currentTime + period - lead;
      setTimeout(function () { once(new Event('ended')); }, Math.max(0, wait * 1000));
    }
    return r;
  };
})(typeof window.__gqEarly === 'number' ? window.__gqEarly : @EARLY@);
