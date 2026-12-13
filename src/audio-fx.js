// Automatic studio mastering chain (Web Audio API):
// - Normal/fast speed (>= 1x): warm punchy bass, clean mud cut, vocal sparkle, subtle stereo width, soft mastering limiter.
// - Slowed speed (< 1x): automatically blends warm studio reverb & wider stereo for a slowed + reverb vibe.
const AudioFX = (() => {
  const PROFILES = {
    punch: {
      bass: 4.2, mud: -1.8, vocal: 2.0, air: 3.2,
      width: 1.22, reverb: 0,
      comp: { threshold: -14, knee: 18, ratio: 3.0, attack: 0.008, release: 0.16 },
      gain: 1.10,
    },
    slowed: {
      bass: 3.6, mud: -1.6, vocal: 1.4, air: 2.2,
      width: 1.30, reverb: 0.22,
      comp: { threshold: -15, knee: 20, ratio: 2.6, attack: 0.010, release: 0.20 },
      gain: 1.07,
    },
  };

  let ctx = null;
  let nodes = null;
  let currentRate = 1;

  function createReverbIR(audioCtx, duration = 2.0, decay = 2.8) {
    const len = Math.floor(audioCtx.sampleRate * duration);
    const buf = audioCtx.createBuffer(2, len, audioCtx.sampleRate);
    for (let ch = 0; ch < 2; ch++) {
      const data = buf.getChannelData(ch);
      let lp = 0;
      for (let i = 0; i < len; i++) {
        const env = Math.pow(1 - i / len, decay);
        lp = lp * 0.78 + (Math.random() * 2 - 1) * 0.22;
        data[i] = lp * env;
      }
    }
    return buf;
  }

  function ensure(audioEl) {
    if (ctx) {
      if (ctx.state === 'suspended') ctx.resume().catch(() => {});
      return true;
    }
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return false;
    ctx = new AC();
    const src = ctx.createMediaElementSource(audioEl);

    const bass = ctx.createBiquadFilter();
    bass.type = 'lowshelf'; bass.frequency.value = 65;

    const mud = ctx.createBiquadFilter();
    mud.type = 'peaking'; mud.frequency.value = 260; mud.Q.value = 1.1;

    const vocal = ctx.createBiquadFilter();
    vocal.type = 'peaking'; vocal.frequency.value = 3100; vocal.Q.value = 0.9;

    const air = ctx.createBiquadFilter();
    air.type = 'highshelf'; air.frequency.value = 10500;

    const splitter = ctx.createChannelSplitter(2);
    const merger = ctx.createChannelMerger(2);
    const gLL = ctx.createGain(), gLR = ctx.createGain();
    const gRR = ctx.createGain(), gRL = ctx.createGain();

    const convolver = ctx.createConvolver();
    convolver.buffer = createReverbIR(ctx);
    const revTone = ctx.createBiquadFilter();
    revTone.type = 'lowpass'; revTone.frequency.value = 4600;
    const revWet = ctx.createGain();
    const revDry = ctx.createGain();

    const comp = ctx.createDynamicsCompressor();
    const makeup = ctx.createGain();

    src.connect(bass);
    bass.connect(mud);
    mud.connect(vocal);
    vocal.connect(air);
    air.connect(splitter);

    splitter.connect(gLL, 0); splitter.connect(gRL, 0);
    splitter.connect(gRR, 1); splitter.connect(gLR, 1);
    gLL.connect(merger, 0, 0); gLR.connect(merger, 0, 0);
    gRR.connect(merger, 0, 1); gRL.connect(merger, 0, 1);

    merger.connect(revDry);
    merger.connect(convolver);
    convolver.connect(revTone);
    revTone.connect(revWet);

    revDry.connect(comp);
    revWet.connect(comp);
    comp.connect(makeup);
    makeup.connect(ctx.destination);

    nodes = { bass, mud, vocal, air, gLL, gLR, gRR, gRL, revWet, revDry, comp, makeup };
    setForRate(currentRate);
    return true;
  }

  function setForRate(rate) {
    currentRate = rate;
    if (!nodes || !ctx) return;
    const t = ctx.currentTime;
    const p = rate < 1 ? PROFILES.slowed : PROFILES.punch;

    nodes.bass.gain.setTargetAtTime(p.bass, t, 0.03);
    nodes.mud.gain.setTargetAtTime(p.mud, t, 0.03);
    nodes.vocal.gain.setTargetAtTime(p.vocal, t, 0.03);
    nodes.air.gain.setTargetAtTime(p.air, t, 0.03);

    const same = 0.5 + p.width * 0.5;
    const cross = 0.5 - p.width * 0.5;
    nodes.gLL.gain.setTargetAtTime(same, t, 0.03);
    nodes.gRR.gain.setTargetAtTime(same, t, 0.03);
    nodes.gLR.gain.setTargetAtTime(cross, t, 0.03);
    nodes.gRL.gain.setTargetAtTime(cross, t, 0.03);

    nodes.revWet.gain.setTargetAtTime(p.reverb, t, 0.05);
    nodes.revDry.gain.setTargetAtTime(1 - p.reverb * 0.35, t, 0.05);

    nodes.comp.threshold.setTargetAtTime(p.comp.threshold, t, 0.03);
    nodes.comp.knee.setTargetAtTime(p.comp.knee, t, 0.03);
    nodes.comp.ratio.setTargetAtTime(p.comp.ratio, t, 0.03);
    nodes.comp.attack.setTargetAtTime(p.comp.attack, t, 0.03);
    nodes.comp.release.setTargetAtTime(p.comp.release, t, 0.03);
    nodes.makeup.gain.setTargetAtTime(p.gain, t, 0.03);
  }

  return { ensure, setForRate };
})();
