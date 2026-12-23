---
name: motion
description: Editable keyframes, named interaction clips, and screen transitions
phase: [generation, maintenance]
trigger:
  keywords: [motion, animation, animate, animated, transition, keyframes, 动效, 动画, 转场, 关键帧]
priority: 29
budget: 950
category: domain
---

Use editable node animations for requested motion. Keep each node's authored
layout and visible end state. When available, use `apply_motion_preset` for
standard effects, inspect timing with `get_motion`, and sample the start,
midpoint, and end of the clip with `get_motion_frames`. Entrances use a `mount`
or `inView` clip; the latter starts when the node enters the viewport. Keep
each screen under 32 motion tracks and respect reduced motion.

Make it feel designed, not generated:
- Movement eases with `{"cubicBezier":[0.251,0.26,0.111,1]}` over 450–650 ms:
  it gathers speed, then settles like a damped spring. Colour uses `standard`,
  150 ms. Exits use `emphasizedAccelerate` and about 60% of the entrance time.
  `linear` is for spins and sampled springs only.
- Real bounce comes from the presets `springUp`, `springIn` and `pop`. Curves
  are clamped at 1, so a cubicBezier cannot overshoot. One bounce per screen,
  on the element that matters most.
- Do not fade-up everything. Follow the layout: a full-bleed hero settles from
  scale 1.04, a sideways rail enters on `translateX`, pictures grow from 0.94,
  lists rise 16–28 px. Body copy and navigation stay still.
- Overlap steps instead of queueing them, and let stagger gaps shrink:
  `delayMs` 0, 60, 110, 150, 180. Finish a group within 300 ms.
- No pulsing glows and no `iterations:"infinite"` unless the brief asks for an
  ambient loop.

Cursor demos: put one cursor layer on top and give it two `mount` clips, one
for `translateX` (`standard`) and one for `translateY` (the curve above), so
it travels in an arc for 450–700 ms. Rest about 100 ms, then scale the cursor
to 0.9 and the button to 0.96 for 90 ms and release over 160 ms. Start the
result on the release, not on arrival.

For a user-triggered sequence, set `trigger:"manual"` and the same nonempty
`id` on every participating layer. Use `delayMs` on each clip to stagger it.
The trigger targets the authored id of the container or layer and runs
matching manual clips throughout that subtree.

```json
{"onTap":[{"play_motion":{"target":"card-stack","animation":"reveal","mode":"restart"}}]}
```

The playback modes are `play`, `restart`, `reverse`, and `stop`. Preserve
the resolved node ids when applying the action with `batch_design`.

A navigation transition can specify `kind`, `durationMs` and `easing`.
Kinds are `slideLeft`, `slideRight`, `slideUp`, `slideDown`, `fade` and
`none`. Start route paths as quoted string expressions.

```json
{"onTap":[{"push":{"path":"'/details'","transition":{"kind":"slideUp","durationMs":300,"easing":"ease_out"}}}]}
```

`replace` accepts the same body. `{"pop":null}` reuses the entering
transition. Use `{"pop":{"transition":{"kind":"none"}}}` for an immediate return.

For neon chart films, use shader fill `preset:"candlesticks_3d"` with OHLC
`bars`, a timed `viewPath` (progress, spacing, scale, cursor), and optional
`cameraPath` (yaw, pitch, focal length, glow). Use `spark_burst` for moving
particles and `iridescent_glass` for translucent rainbow spheres. These are
procedural surfaces with sampled camera paths; keep labels as editable text.
See `motion-graphics` for parameters. They follow the timeline playhead and MP4
frame clock. Add a finite root animation to establish the clip duration.
Audio can be imported or generated with `generate_voiceover` using
`provider:"neural"` for online natural speech, then mixed into MP4.
