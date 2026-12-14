// Automatic studio mastering chain + Voice-Chat Broadcast Bus (Web Audio API):
// - Local bus (headphones/speakers): punchy studio mastering (>= 1x) or warm slowed reverb (< 1x),
//   with independent localGain so local volume never affects teammates.
// - Broadcast bus (Discord / Messenger / in-game voice via Virtual Cable):
//   Opus/voice-chat optimized EQ (55 Hz HPF, 320 Hz clean, 2.8 kHz clarity, 14 kHz smooth LPF),
//   mono-safe stereo blend, broadcast compressor/limiter (anti-gate & anti-clipping),
//   plus optional real microphone passthrough with automatic voice ducking (-9 dB when you speak)
//   and zero local self-echo.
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
  let shareNodes = null;
  let currentRate = 1;
  let localVolume = 0.8;

  // Broadcast / mic state
  let shareActive = false;
  let shareVolume = 0.7;
  let shareOutEl = null;
  let micStream = null;
  let micSource = null;
  let micFilter = null;
  let micAnalyser = null;
  let micGain = null;
  let duckRaf = 0;
  let duckHoldUntil = 0;
  let duckBuf = null;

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
    // Move local volume control into Web Audio localGain so broadcast volume stays independent.
    localVolume = Number.isFinite(audioEl.volume) ? audioEl.volume : localVolume;
    audioEl.volume = 1;
    const src = ctx.createMediaElementSource(audioEl);

    /* ---- Bus 1: Local studio mastering chain ---- */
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
    const localGain = ctx.createGain();
    localGain.gain.value = localVolume;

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
    makeup.connect(localGain);
    localGain.connect(ctx.destination);

    /* ---- Bus 2: Voice-chat broadcast bus (Discord / Messenger / in-game voice) ---- */
    const sHp = ctx.createBiquadFilter();
    sHp.type = 'highpass'; sHp.frequency.value = 55; sHp.Q.value = 0.7;

    const sMud = ctx.createBiquadFilter();
    sMud.type = 'peaking'; sMud.frequency.value = 320; sMud.Q.value = 1.0; sMud.gain.value = -1.5;

    const sPres = ctx.createBiquadFilter();
    sPres.type = 'peaking'; sPres.frequency.value = 2800; sPres.Q.value = 0.9; sPres.gain.value = 2.2;

    const sLp = ctx.createBiquadFilter();
    sLp.type = 'lowpass'; sLp.frequency.value = 14000; sLp.Q.value = 0.7;

    // Mono-safe stereo width (0.78) prevents phase cancellation on mono voice channels.
    const sSplit = ctx.createChannelSplitter(2);
    const sMerge = ctx.createChannelMerger(2);
    const w = 0.78;
    const sSame = 0.5 + w * 0.5;
    const sCross = 0.5 - w * 0.5;
    const sLL = ctx.createGain(), sLR = ctx.createGain();
    const sRR = ctx.createGain(), sRL = ctx.createGain();
    sLL.gain.value = sSame; sRR.gain.value = sSame;
    sLR.gain.value = sCross; sRL.gain.value = sCross;

    // Steady broadcast dynamics: keeps quiet intros above noise gate & prevents loud drops clipping.
    const sComp = ctx.createDynamicsCompressor();
    sComp.threshold.value = -16;
    sComp.knee.value = 12;
    sComp.ratio.value = 4.5;
    sComp.attack.value = 0.003;
    sComp.release.value = 0.14;

    const duckGain = ctx.createGain();
    duckGain.gain.value = 1.0;

    const shareGain = ctx.createGain();
    shareGain.gain.value = 0; // silent until broadcast is turned ON

    const shareDest = ctx.createMediaStreamDestination();

    src.connect(sHp);
    sHp.connect(sMud);
    sMud.connect(sPres);
    sPres.connect(sLp);
    sLp.connect(sSplit);
    sSplit.connect(sLL, 0); sSplit.connect(sRL, 0);
    sSplit.connect(sRR, 1); sSplit.connect(sLR, 1);
    sLL.connect(sMerge, 0, 0); sLR.connect(sMerge, 0, 0);
    sRR.connect(sMerge, 0, 1); sRL.connect(sMerge, 0, 1);
    sMerge.connect(sComp);
    sComp.connect(duckGain);
    duckGain.connect(shareGain);
    shareGain.connect(shareDest);

    nodes = { bass, mud, vocal, air, gLL, gLR, gRR, gRL, revWet, revDry, comp, makeup, localGain };
    shareNodes = { duckGain, shareGain, shareDest };
    setForRate(currentRate);
    return true;
  }

  function setLocalVolume(v) {
    localVolume = Math.min(1, Math.max(0, Number(v) || 0));
    if (nodes && ctx) {
      nodes.localGain.gain.setTargetAtTime(localVolume, ctx.currentTime, 0.015);
      return true;
    }
    return false;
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

  function stopMicMix() {
    cancelAnimationFrame(duckRaf);
    duckRaf = 0;
    try { micSource?.disconnect(); } catch {}
    try { micFilter?.disconnect(); } catch {}
    try { micAnalyser?.disconnect(); } catch {}
    try { micGain?.disconnect(); } catch {}
    micSource = micFilter = micAnalyser = micGain = null;
    if (micStream) {
      micStream.getTracks().forEach(t => t.stop());
      micStream = null;
    }
    if (shareNodes && ctx) {
      shareNodes.duckGain.gain.setTargetAtTime(1.0, ctx.currentTime, 0.08);
    }
  }

  function runDuckLoop() {
    if (!shareActive || !micAnalyser || !shareNodes || !ctx) {
      duckRaf = 0;
      return;
    }
    micAnalyser.getFloatTimeDomainData(duckBuf);
    let sum = 0;
    for (let i = 0; i < duckBuf.length; i++) sum += duckBuf[i] * duckBuf[i];
    const rms = Math.sqrt(sum / duckBuf.length);
    const now = performance.now();
    if (rms > 0.028) duckHoldUntil = now + 380;
    const talking = now < duckHoldUntil;
    // Duck music smoothly by ~9 dB while user speaks so teammates hear callouts clearly.
    shareNodes.duckGain.gain.setTargetAtTime(talking ? 0.35 : 1.0, ctx.currentTime, talking ? 0.03 : 0.16);
    duckRaf = requestAnimationFrame(runDuckLoop);
  }

  const VIRTUAL_IN_RE = /cable output|voicemeeter out|virtual|stereo mix|what u hear/i;

  async function attachMicMix(micId) {
    stopMicMix();
    if (!shareActive || !ctx || !shareNodes || !navigator.mediaDevices?.getUserMedia) return false;
    const constraints = {
      audio: {
        deviceId: micId ? { exact: micId } : undefined,
        echoCancellation: false,
        noiseSuppression: true,
        autoGainControl: true,
      },
    };
    micStream = await navigator.mediaDevices.getUserMedia(constraints);
    const track = micStream.getAudioTracks()[0];
    // Hard safety guard: never feed a virtual cable output back into itself (prevents audio feedback loop).
    if (!shareActive || !track || VIRTUAL_IN_RE.test(track.label || '')) {
      stopMicMix();
      return false;
    }
    micSource = ctx.createMediaStreamSource(micStream);
    micFilter = ctx.createBiquadFilter();
    micFilter.type = 'highpass';
    micFilter.frequency.value = 85;
    micAnalyser = ctx.createAnalyser();
    micAnalyser.fftSize = 256;
    duckBuf = new Float32Array(micAnalyser.fftSize);
    micGain = ctx.createGain();
    micGain.gain.value = 1.0;

    // Route user's real mic ONLY into shareDest (never ctx.destination -> zero self-echo).
    micSource.connect(micFilter);
    micFilter.connect(micAnalyser);
    micFilter.connect(micGain);
    micGain.connect(shareNodes.shareDest);
    duckRaf = requestAnimationFrame(runDuckLoop);
    return true;
  }

  function applyShareGain() {
    if (!shareNodes || !ctx) return;
    // 0.78 ceiling gives clean headroom so voice-chat input never clips.
    const target = shareActive ? shareVolume * 0.78 : 0;
    shareNodes.shareGain.gain.setTargetAtTime(target, ctx.currentTime, 0.025);
  }

  async function startShare({ audioEl, outEl, sinkId, volume = 0.7, mixMic = true, micId = '' }) {
    if (!sinkId || typeof outEl.setSinkId !== 'function') {
      throw new Error('No virtual audio output selected');
    }
    if (!ensure(audioEl)) throw new Error('Web Audio unavailable');
    if (ctx.state === 'suspended') await ctx.resume();
    shareOutEl = outEl;
    shareVolume = Math.min(1, Math.max(0, Number(volume) || 0));

    if (outEl.srcObject !== shareNodes.shareDest.stream) {
      outEl.srcObject = shareNodes.shareDest.stream;
    }
    await outEl.setSinkId(sinkId);
    await outEl.play();
    shareActive = true;
    applyShareGain();

    let micOk = false;
    if (mixMic) {
      try {
        micOk = await attachMicMix(micId);
      } catch {
        micOk = false;
      }
    } else {
      stopMicMix();
    }
    return { active: true, micOk };
  }

  function stopShare() {
    shareActive = false;
    stopMicMix();
    applyShareGain();
    if (shareOutEl) {
      try { shareOutEl.pause(); } catch {}
    }
  }

  function setShareVolume(v) {
    shareVolume = Math.min(1, Math.max(0, Number(v) || 0));
    applyShareGain();
  }

  async function setShareSink(sinkId) {
    if (shareOutEl && sinkId && typeof shareOutEl.setSinkId === 'function') {
      await shareOutEl.setSinkId(sinkId);
    }
  }

  async function setShareMic(enabled, micId) {
    if (!shareActive) return false;
    if (!enabled) {
      stopMicMix();
      return false;
    }
    return attachMicMix(micId);
  }

  return {
    ensure,
    setLocalVolume,
    setForRate,
    startShare,
    stopShare,
    setShareVolume,
    setShareSink,
    setShareMic,
    isSharing: () => shareActive,
  };
})();
