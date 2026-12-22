// HTML export clock. Seconds in, unit step response out (unit mass, rest at 0).
(() => {
  function spring(seconds, stiffness, damping) {
    const t = Math.max(0, seconds);
    const a = damping / 2;
    const b = Math.sqrt(stiffness - a * a);
    return 1 - Math.exp(-a * t) * (Math.cos(b * t) + a / b * Math.sin(b * t));
  }
  window.springPop = seconds => spring(seconds, 320, 20);
  window.springSnappy = seconds => spring(seconds, 380, 32);

  let time = null;
  const clips = new Map();
  function sample() {
    for (const animation of document.getAnimations()) {
      if (!clips.has(animation)) {
        clips.set(animation, {start: time, play: animation.playState === "running"});
      }
    }
    for (const [animation, clip] of clips) {
      if (animation.playState === "idle") {
        clips.delete(animation);
        continue;
      }
      animation.pause();
      animation.currentTime = Math.max(0, time - clip.start);
    }
  }

  const clock = window.opFrameClock = {
    now: () => time ?? performance.now(),
    capturing: () => time !== null,
    restart(animation) {
      if (time !== null) clips.set(animation, {start: time, play: true});
    },
  };

  window.setFrame = function setFrame(frameIndex, fps) {
    fps ??= 60;
    const ms = frameIndex * 1000 / fps;
    if (!Number.isSafeInteger(frameIndex) || frameIndex < 0 ||
        !Number.isFinite(fps) || fps <= 0 || !Number.isFinite(ms)) {
      throw new RangeError("Expected a nonnegative frame and positive finite fps");
    }
    if (time === null) {
      const real = performance.now();
      time = 0;
      clock.shift?.(-real);
      document.documentElement.setAttribute("data-op-capture", "");
    }
    // Capture already-mounted CSS clips at their original time origin.
    sample();
    clock.advance?.(ms, at => { time = at; sample(); });
    time = ms;
    sample();
    return ms;
  };

  window.opResumeMotion = () => {
    if (time === null) return;
    clock.shift?.(performance.now() - time);
    time = null;
    document.documentElement.removeAttribute("data-op-capture");
    for (const [animation, clip] of clips) {
      if (clip.play && animation.playState !== "idle") animation.play();
    }
    clips.clear();
    clock.resume?.();
  };

  if (window.name === "op-capture" || new URLSearchParams(location.search).get("capture") === "1") window.setFrame(0, 60);
})();
