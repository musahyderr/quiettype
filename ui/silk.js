// The silk and the woven sky: Quiet Type's look, shared by the window and the pill, so both
// always wear the same colours. Everything is computed here; there are no picture files.
//
// Each theme is four colours (two soft, one deep, one bright) and a way of folding:
// 0 waves, 1 pools, 2 rings, 3 a fan, 4 feathers. A dark one also has d, the shadow between
// the folds, and l, the light along their edges; words on it are light.
const SILK_THEMES = {
  prism: { name: "Kingfisher", a: [.55, .73, .93], b: [.98, .73, .55], c: [.13, .39, .80], f: [.94, .36, .17], fold: 0, accent: "#2163cc" },
  candy: { name: "Flamingo", a: [.80, .76, .97], b: [.99, .78, .85], c: [.52, .43, .90], f: [.96, .35, .56], fold: 1, accent: "#6f55d6" },
  lagoon: { name: "Lovebird", a: [.62, .90, .88], b: [.99, .82, .74], c: [.02, .50, .60], f: [.98, .46, .38], fold: 2, accent: "#04788f" },
  aero: { name: "Hummingbird", a: [.62, .84, .98], b: [.82, .94, .64], c: [.07, .47, .88], f: [.36, .72, .18], fold: 3, accent: "#1069c4" },
  jackdaw: { name: "Jackdaw", a: [.075, .085, .11], b: [.30, .31, .33], c: [.04, .17, .22], f: [.46, .46, .47], d: [.03, .033, .04], l: [.70, .75, .78], fold: 4, accent: "#2c5a68" },
};
const Silk = (() => {
  const HEAD = `precision highp float;
uniform vec2 R, H; uniform float P, S, K, T, Q, Z, V; uniform vec3 A, B, C, F, D, L;
float h(vec2 p) { vec3 a = fract(vec3(p.xyx) * .1031); a += dot(a, a.yzx + 33.33); return fract((a.x + a.y) * a.z); }
float n(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * f * (f * (f * 6. - 15.) + 10.);
  return mix(mix(h(i), h(i + vec2(1, 0)), f.x), mix(h(i + vec2(0, 1)), h(i + 1.), f.x), f.y); }
float fb(vec2 p) { float v = 0., a = .5; for (int i = 0; i < 4; i++) { v += a * n(p); p = mat2(1.6, 1.2, -1.2, 1.6) * p + 7.; a *= .5; } return v; }
`;
  const SILK = HEAD + `void main() {
  vec2 x = gl_FragCoord.xy / P, u = x / R; float g = h(gl_FragCoord.xy + S);
  vec2 l = (x - .5 * R) / 150. * Z, p = l + S * 3.7;
  float k = K < 0. ? smoothstep(.3, 1.05, u.x) * .8 : K, w = 1. - k;
  vec2 q = vec2(n(p * .9 + T * .05), n(p * .9 + 4.7 - T * .04)) - .5;
  vec2 r = vec2(n(p * 1.1 + q * 2.6 + 1.7 - T * .035), n(p * 1.1 + q * 2.6 + 8.3 + T * .045)) - .5;
  vec2 hp = (x - H) / max(R.y, 150.); r += hp * exp(-dot(hp, hp) * 9.) * 1.1; r *= 1. + V;
  float s = S * .31 + l.y * mix(.55, 1.15, k) + l.x * .3 * w + dot(r, vec2(2.1, 2.6)) * w + q.x * .25 + T * .03;
  if (Q == 1.) { float m = 9.; vec2 far = min(R / 150. * Z * 2.05, vec2(3.2, 1.6));
    for (int i = 0; i < 6; i++) { float j = float(i);
      vec2 o = vec2(h(vec2(j, S)) - .5, h(vec2(S, j + 9.)) - .5) * far + .1 * vec2(sin(T * .4 + j * 2.), cos(T * .33 + j));
      m = min(m, length(l + r * .4 * w - o)); }
    s = m * 2.1 + .1; }
  if (Q == 2.) s = length((l - vec2(-.3, .3)) * vec2(1., 1.5) + r * .5 * w) * 2.7 - T * .07;
  if (Q == 3.) { vec2 o = l - vec2(-.95, -.85); s = atan(o.y, o.x) * 3.1 + length(o) * .4 + dot(r, vec2(.75)) * w + T * .025; }
  if (Q == 4.) { vec2 o = mat2(.94, .34, -.34, .94) * l; float y = o.y - .16 * sin(o.x * 1.5 + S) - r.y * .3 * w, z = abs(fract(o.y * .8 + r.x * .1 * w) - .5);
    s = o.x * 2.1 - abs(y) * 2.1 + z * .9 + dot(r, vec2(.35)) * w + T * .025; }
  float t = fract(s), e = mix(.72, .5, k), f = smoothstep(0., e, t) * (1. - smoothstep(mix(e + .12, e, k), 1., t));
  float f2 = smoothstep(.25, .8, n(p * .8 + r * 2.2 * w + 3.1));
  vec3 c = mix(D, mix(A, B, f2), smoothstep(0., .6, f));
  c = mix(c, mix(C, F, smoothstep(.35, .65, f2)), smoothstep(.55, 1., f) * mix(.95, .35, k));
  c = mix(c, L, smoothstep(.1, 0., abs(t - .93)) * w * .75);
  gl_FragColor = vec4(c + (g - .5) * .095, 1.);
}`;
  const SKY = HEAD + `void main() {
  vec2 x = gl_FragCoord.xy / P, u = x / R; float g = h(gl_FragCoord.xy + S);
  vec2 p = x + (vec2(n(x * .36 + S), n(x * .36 + 31.)) - .5) * 13. + (vec2(g, h(gl_FragCoord.yx + 3.)) - .5) * 7.;
  float weave = (n(vec2(x.x * .75 + x.y * .35, x.y * .6 - x.x * .2)) - .5) * .17 + (g - .5) * .07;
  vec3 cloud = mix(vec3(.93, .89, .80), vec3(.60, .66, .72), smoothstep(.38, .72, fb(p / 210. + S * 2. + 20.)));
  vec3 c = mix(vec3(.29, .56, .84), vec3(.07, .27, .64), smoothstep(0., 1., u.y + (fb(p / 300.) - .5) * .4));
  vec2 m = (u - vec2(1., .93)) * vec2(2.6, 2.2), o = (u - vec2(-.02, .36)) * vec2(5., 2.4);
  float d = fb(p / 150. + S) + .36 * exp(-dot(m, m)) + .34 * exp(-dot(o, o));
  gl_FragColor = vec4(mix(c, cloud, smoothstep(.705, .735, d)) + weave, 1.);
}`;

  // Liquid mercury on dark cloth, for the older pills: drops that pull at each other, with the
  // theme's four colours mirrored in them.
  const MERCURY = HEAD + `
float join(float a, float b, float k) { float i = clamp(.5 + .5 * (b - a) / k, 0., 1.); return mix(b, a, i) - k * i * (1. - i); }
float drops(vec2 p) {
  p += (vec2(n(p * 2.6 + S), n(p * 2.6 + S + 9.)) - .5) * .16;
  p += V * .07 * vec2(sin(T * 11. + p.y * 6.), cos(T * 9. + p.x * 5.)); p.x /= 1. + V * .28 * sin(T * 8.); // picked: it wobbles
  float a = S * 1.7, d = length(p - vec2(-.1, .02)) - .34;
  d = join(d, length(p - vec2(.42 + .05 * sin(a), -.13 + .1 * cos(a))) - .17, .2);
  d = join(d, length(p - vec2(-.62, .17 * sin(a + 1.))) - .1, .2);
  return min(d, min(length(p - vec2(.83, .2 * cos(a * 1.3))) - .062, length(p - vec2(-.95, -.2 * sin(a))) - .04));
}
float up(vec2 p) { float t = clamp(-drops(p) / .3, 0., 1.); return .3 * sqrt(t * (2. - t)); }
void main() {
  vec2 x = gl_FragCoord.xy / P, u = x / R, p = (x - .5 * R) / R.y; float g = h(gl_FragCoord.xy + S);
  float y = u.y + (n(vec2(u.x * 3. + S, S)) - .5) * .5, m = u.x + (n(p * 1.4 + S) - .5) * .5;
  vec3 four = mix(mix(A, B, smoothstep(.05, .38, m)), mix(C, F, smoothstep(.62, .95, m)), smoothstep(.36, .66, m));
  vec3 c = mix(vec3(.055, .06, .075), four, .8 * smoothstep(.75, -.15, y));
  float d = drops(p), e = .006;
  c *= 1. - .6 * smoothstep(.16, -.02, drops(p + vec2(-.02, .1)));
  vec2 s = vec2(up(p + vec2(e, 0)) - up(p - vec2(e, 0)), up(p + vec2(0, e)) - up(p - vec2(0, e))) / (2. * e);
  vec3 k = normalize(vec3(-s, 1.)); vec2 r = 2. * k.z * k.xy;
  float w = (n(r * 1.5 + p * 1.8 + S) - .5) * .7, v = r.y + w * .8, q = r.x * .5 + .5 + w * .6;
  vec3 tint = mix(mix(A, B, smoothstep(.1, .4, q)), mix(C, F, smoothstep(.6, .9, q)), smoothstep(.35, .65, q));
  vec3 l = mix(tint * .9, vec3(.05, .055, .075), smoothstep(-.42, -.12, v));
  l = mix(l, mix(tint, vec3(.86, .88, .92), .55), smoothstep(-.06, .2, v));
  l = mix(l, tint * .55 + .06, smoothstep(.36, .62, v));
  l = mix(l, vec3(1., .99, .97), smoothstep(.7, .86, v));
  l = mix(l, tint * 1.15, .55 * smoothstep(.55, .12, k.z));
  c = mix(c, l, smoothstep(.006, -.006, d));
  gl_FragColor = vec4(c + (g - .5) * .085, 1.);
}`;

  // The coloured lights of an older pill on their dark cloth, without the drops: for the Talk
  // page. They wander slowly, rise with your voice, and one follows the pointer.
  const LIGHTS = HEAD + `void main() {
  vec2 x = gl_FragCoord.xy / P, u = x / R, p = (x - .5 * R) / R.y; float g = h(gl_FragCoord.xy + S);
  float t = T * .16, m = u.x + (n(vec2(u.x * 1.6 - t * .5, u.y * .7 + t * .35 + S)) - .5) * .75;
  vec3 four = mix(mix(A, B, smoothstep(.05, .38, m)), mix(C, F, smoothstep(.62, .95, m)), smoothstep(.36, .66, m));
  float wave = n(vec2(p.x * .75 + t, S + t * .45)) * .62 + n(vec2(p.x * 1.5 - t * .8, S + 9. + t * .3)) * .38;
  float top = .22 + wave * .95 + V * .5, glow = smoothstep(top, top - .85, u.y);
  vec2 hp = (x - H) / R.y; glow += .4 * exp(-dot(hp, hp) * 5.);
  vec3 c = mix(vec3(.055, .06, .075), four, min(glow, 1.) * (.86 + V * .14));
  gl_FragColor = vec4(c + (g - .5) * .085, 1.);
}`;

  // One drawing surface for the whole page. It only ever grows, so nothing is rebuilt between
  // frames; each picture is copied from it onto its own canvas.
  const surface = document.createElement("canvas");
  const gl = surface.getContext("webgl", { premultipliedAlpha: true, preserveDrawingBuffer: true, antialias: false, depth: false, powerPreference: "low-power" });
  const side = gl && gl.getExtension("KHR_parallel_shader_compile");
  const painters = {}, waiting = [];
  let using = null;
  // No graphics chip: the processor paints, so callers should paint seldom.
  const slow = !gl || (() => {
    const info = gl.getExtension("WEBGL_debug_renderer_info");
    return /swiftshader|basic render|llvmpipe|softpipe|software/i.test(info ? String(gl.getParameter(info.UNMASKED_RENDERER_WEBGL)) : "");
  })();

  // Prepared in the background, so opening the page never waits for them.
  function prepare(kind, source) {
    const p = gl.createProgram();
    for (const [type, text] of [[gl.VERTEX_SHADER, "attribute vec2 a; void main() { gl_Position = vec4(a, 0, 1); }"], [gl.FRAGMENT_SHADER, source]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, text); gl.compileShader(s); gl.attachShader(p, s);
    }
    gl.bindAttribLocation(p, 0, "a"); gl.linkProgram(p);
    const done = () => {
      if (side && !gl.getProgramParameter(p, side.COMPLETION_STATUS_KHR)) return setTimeout(done, 30);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) return console.error(kind, gl.getProgramInfoLog(p));
      const at = {};
      for (const name of "RHPSKTQZVABCFDL") at[name] = gl.getUniformLocation(p, name);
      painters[kind] = { p, at };
      waiting.forEach((f) => f());
    };
    setTimeout(done, 0);
  }
  function start(kinds) {
    if (!gl) return;
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    for (const kind of kinds) prepare(kind, { sky: SKY, mercury: MERCURY, lights: LIGHTS }[kind] || SILK);
  }

  // Paints one picture onto `canvas` at its size on the page. False if it can't yet.
  //   kind   "silk" or "sky"        theme  one of SILK_THEMES     seed  which piece of cloth
  //   time   how far it has moved   clear  0 folded .. 1 smooth (-1: smooth towards the right)
  //   zoom   bigger shows more folds       at    [x, y] of the pointer, which pushes the cloth
  //   voice  how loud you are, 0 .. 1: the folds swell
  function paint(canvas, { kind = "silk", theme = "prism", seed = 14, time = 0, clear = 0, zoom = 0, at = null, scale = 0, voice = 0, colours = null }) {
    const w = canvas.clientWidth, h = canvas.clientHeight, painter = painters[kind];
    if (!w || !h || !painter || gl.isContextLost()) return false;
    const d = scale || Math.min(devicePixelRatio || 1, 1.5), W = Math.round(w * d), Hh = Math.round(h * d);
    if (surface.width < W) surface.width = W;
    if (surface.height < Hh) surface.height = Hh;
    if (canvas.width !== W || canvas.height !== Hh) { canvas.width = W; canvas.height = Hh; }
    const t = colours || SILK_THEMES[theme] || SILK_THEMES.prism, U = painter.at;
    if (using !== painter) { using = painter; gl.useProgram(painter.p); }
    gl.viewport(0, 0, W, Hh);
    gl.uniform2f(U.R, w, h); gl.uniform1f(U.P, d); gl.uniform1f(U.S, seed); gl.uniform1f(U.T, time);
    gl.uniform1f(U.K, clear); gl.uniform1f(U.Q, t.fold || 0); gl.uniform1f(U.V, voice);
    gl.uniform1f(U.Z, zoom || (150 / Math.max(h, 150)) * (h < 90 ? 2.6 : w > h * 1.7 ? 0.72 : 1.2));
    gl.uniform2f(U.H, at ? at[0] : -9999, at ? h - at[1] : -9999);
    gl.uniform3fv(U.A, t.a); gl.uniform3fv(U.B, t.b); gl.uniform3fv(U.C, t.c); gl.uniform3fv(U.F, t.f);
    gl.uniform3fv(U.D, t.d || [.965, .94, .89]); gl.uniform3fv(U.L, t.l || [1, .985, .96]);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    canvas.getContext("2d").drawImage(surface, 0, surface.height - Hh, W, Hh, 0, 0, W, Hh);
    return true;
  }
  const css = (c) => "rgb(" + c.map((v) => Math.round(v * 255)) + ")";
  return {
    slow, start, paint,
    // Runs `f` each time a painter becomes ready.
    whenReady(f) { waiting.push(f); },
    // The same colours as a plain gradient, for a system that can't draw the cloth.
    plain(theme) { const t = SILK_THEMES[theme] || SILK_THEMES.prism; return `linear-gradient(115deg, ${css(t.c)}, ${css(t.a)} 35%, ${t.d ? css(t.d) : "#f7ecd8"} 60%, ${css(t.b)} 80%, ${css(t.f)})`; },
  };
})();
