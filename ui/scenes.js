// mello's colour-theme scenes: one WebGL fragment shader each, drawn behind the whole window.
// Each takes R (size in pixels), T (seconds) and M (the pointer, -1..1, eased), and keeps the
// middle of the window calm so the text above it stays easy to read.
//
//  - Frutiger Aero: a clear morning. High sky, a low sun with a lens streak, light ribbons
//    sweeping across, and two glossy green hills with a shine along their crests.
//  - Cotton Candy: spun-sugar clouds at golden hour. Banks of cloud lit pink on the sun's
//    side and lilac in their shadows, with a clear opening through the middle.
//  - Blue Lagoon: looking straight down into a shallow lagoon at noon. Rippled sand under
//    clear water that deepens from pale turquoise to blue, nets of sunlight dancing on
//    the sand, and slow cloud shadows passing over.

const SCENE_COMMON = `
precision highp float;
uniform vec2 R;
uniform float T;
uniform vec2 M;
float hash(vec2 p){ vec3 q=fract(p.xyx*vec3(.1031,.1030,.0973)); q+=dot(q,q.yzx+33.33); return fract((q.x+q.y)*q.z); }
vec2 hash2(vec2 p){ return vec2(hash(p), hash(p+19.19)); }
float noise(vec2 p){ vec2 i=floor(p), f=fract(p); f=f*f*(3.-2.*f);
  return mix(mix(hash(i),hash(i+vec2(1,0)),f.x), mix(hash(i+vec2(0,1)),hash(i+1.),f.x), f.y); }
float fbm(vec2 p){ float s=0., a=.5; for(int i=0;i<5;i++){ s+=a*noise(p); p=p*2.03+vec2(1.7,9.2); a*=.5; } return s; }
`;

const SHADERS = {
  aero: SCENE_COMMON + `
float hill(float x, float base, float a1, float f1, float a2, float f2, float ph){
  return base + a1*sin(x*f1+ph) + a2*sin(x*f2+ph*1.7);
}
void main(){
  vec2 uv = gl_FragCoord.xy / R;
  float asp = R.x / R.y;
  vec2 p = vec2((uv.x - .5) * asp, uv.y);
  float px = 1.5 / R.y;

  // Sky: deep blue overhead, clear blue, then a bright haze at the horizon.
  vec3 col = mix(vec3(.80,.93,1.), vec3(.38,.72,.98), smoothstep(.22,.62,uv.y));
  col = mix(col, vec3(.07,.40,.85), smoothstep(.62,1.05,uv.y));

  // Sun, high on the right, with a soft bloom and a horizontal lens streak.
  vec2 sun = vec2(.30*asp + M.x*.03, .88 + M.y*.02);
  float sd = length(p - sun);
  col += vec3(1.,.98,.88) * (exp(-sd*14.)*.95 + exp(-sd*3.)*.22);
  col += vec3(.85,.93,1.) * exp(-abs(p.y - sun.y)*90.) * exp(-abs(p.x - sun.x)*1.6) * .35;
  // Slowly turning rays from the sun.
  vec2 sv = p - sun;
  float ang = atan(sv.y, sv.x);
  float rays = pow(.5 + .5*sin(ang*13. + T*.25), 6.) * .6 + pow(.5 + .5*sin(ang*7. - T*.18 + 1.3), 8.) * .4;
  col += vec3(1.,.98,.9) * rays * exp(-sd*1.7) * .16;
  // Lens ghosts on the line from the sun through the middle, sliding with the pointer.
  for (int i = 1; i < 4; i++) {
    float fi = float(i);
    vec2 gp = sun + (vec2(0., .5) - sun) * (fi*.55 + .2);
    float gd = length(p - gp);
    col += mix(vec3(.6,1.,.8), vec3(.7,.8,1.), fi/3.) * smoothstep(.05*fi, .045*fi, gd) * smoothstep(.0, .045*fi, gd) * .05;
  }

  // Fair-weather clouds drifting right, thinning towards the top.
  vec2 cq = vec2(p.x*1.1 - T*.035, p.y*2.6);
  float c = fbm(cq*1.7 + vec2(0., T*.01));
  float cm = smoothstep(.52,.78,c) * smoothstep(.30,.55,uv.y) * (1. - .6*smoothstep(.85,1.,uv.y));
  float lit = smoothstep(.5,.9, c + (p.y - .5)*.25);
  col = mix(col, mix(vec3(.82,.90,.99), vec3(1.), lit), cm*.9);

  // Light ribbons sweeping across the sky.
  for (int i = 0; i < 3; i++) {
    float fi = float(i);
    float y = .44 + fi*.045 + .09*sin(p.x*1.25 + T*.32 + fi*1.9) + .03*sin(p.x*3.1 - T*.21 + fi);
    float d = p.y - y;
    float edge = smoothstep(-1.1*asp*.5, -.2, p.x) * (1. - smoothstep(.2, .55*asp, p.x));
    float shimmer = .7 + .3*sin(p.x*9. - T*1.4 + fi*2.);
    float band = (exp(-d*d*2600.)*.7 + exp(-d*d*120.)*.14) * shimmer;
    col += mix(vec3(.75,1.,.85), vec3(1.), fi*.5) * band * edge;
  }

  // Back hill: soft, hazier green.
  float h1 = hill(p.x, .27, .045, 1.4, .02, 3.3, 1.2 + M.x*.04);
  float in1 = smoothstep(0., px*2., h1 - p.y);
  vec3 g1 = mix(vec3(.30,.62,.22), vec3(.62,.84,.40), smoothstep(h1-.12, h1, p.y));
  g1 = mix(g1, vec3(.70,.86,.80), .25);
  col = mix(col, g1, in1);

  // Front hill: rich grass green with a glossy shine just under its crest.
  float h2 = hill(p.x, .15, .07, .95, .025, 2.6, -.6 + M.x*.08);
  float in2 = smoothstep(0., px*2., h2 - p.y);
  float depth = h2 - p.y;
  vec3 g2 = mix(vec3(.13,.47,.08), vec3(.42,.78,.12), smoothstep(.22, 0., depth));
  g2 += (noise(p*vec2(140.,420.)) - .5) * .05;
  // Wind running through the grass in bright waves.
  float wind = .5 + .5*sin(p.x*5. - T*1.3 + noise(p*vec2(3.,8.) + T*.2)*3.);
  g2 *= .9 + .2 * wind * smoothstep(.28, .0, depth);
  g2 += vec3(.9,1.,.75) * exp(-pow((depth - .022)*70., 2.)) * .45;
  g2 += vec3(1.) * exp(-pow((depth - .010)*160., 2.)) * .25 * smoothstep(-.4, .6, p.x - sun.x + .8);
  col = mix(col, g2, in2);

  // A gentle vignette keeps the corners from glaring.
  col *= 1. - .10 * pow(length(uv - .5) * 1.25, 2.);
  gl_FragColor = vec4(col, 1.);
}
`,

  candy: SCENE_COMMON + `
// The top of a cloud: overlapping round bumps (each the top of a circle), so the edge
// is scalloped like real cumulus.
float lobes(float x, float sz, float seed){
  float i = floor(x / sz), e = -1.;
  for (int k = -1; k <= 1; k++) {
    float c = i + float(k);
    float cx = (c + .5 + (hash(vec2(c, seed)) - .5) * .6) * sz;
    float r = sz * (.6 + .5 * hash(vec2(c, seed + 1.)));
    float dx = x - cx;
    float breathe = sin(T*.7 + hash(vec2(c, seed + 4.))*6.2831) * r * .09;
    e = max(e, sqrt(max(0., r*r - dx*dx)) - r*.3 + (hash(vec2(c, seed + 2.)) - .5) * sz * .5 + breathe);
  }
  return e;
}
// One bank of cumulus: a lumpy, rounded top edge, a rim lit by the low sun, lilac shadow
// deeper in, and a soft fluffy fringe. 'down' flips it to hang from the top of the sky.
vec3 bank(vec3 col, vec2 p, float base, float amp, float freq, float speed, float seed,
          vec3 rim, vec3 body, vec3 shadow, float haze, float down){
  float x = p.x, y = mix(p.y, 1. - p.y, down);
  float xs = x + T*speed;
  float big = lobes(xs, .42/freq, seed);
  float small = lobes(xs + 1.3, .16/freq, seed + 5.);
  float e = base + amp*(noise(vec2(xs*freq*.5, seed))*.8 - .4) + max(big, big*.85 + small*.55);
  float dd = e - y;
  float fringe = (noise(p*vec2(38., 38.) + seed) - .5) * .012;
  float inside = smoothstep(-.004, .006, dd + fringe);
  // Inner lobes: little rounded ridges below the top edge, each with its own lit rim.
  float lobes = noise(vec2(x*freq*3.3 + T*speed, y*9. + seed));
  float depthShade = smoothstep(.02, .30, dd - lobes*.04);
  vec3 c = mix(rim, body, smoothstep(0., .03, dd));
  c = mix(c, shadow, depthShade * .7);
  c += rim * exp(-dd*55.) * (.25 + .15*sin(x*28. - T*1.8 + seed));
  c = mix(c, col, haze);
  return mix(col, c, inside);
}
void main(){
  vec2 uv = gl_FragCoord.xy / R;
  float asp = R.x / R.y;
  vec2 p = vec2((uv.x - .5) * asp + M.x*.02, uv.y);

  // Golden-hour sky: lilac overhead, rose in the middle, peach at the horizon.
  vec3 col = mix(vec3(1.,.87,.76), vec3(1.,.77,.86), smoothstep(.05,.45,uv.y));
  col = mix(col, vec3(.80,.74,1.), smoothstep(.45,1.,uv.y));

  // The low sun, peeking over the back clouds.
  vec2 sun = vec2(-.20*asp + M.x*.04, .27 + M.y*.02);
  float sd = length(p - sun);
  col += vec3(1.,.92,.78) * (exp(-sd*9.)*.7 + exp(-sd*2.)*.2) * (1. + .08*sin(T*.9));
  // Warm rays fanning out from the low sun through the gap in the clouds.
  vec2 sv = p - sun;
  float ang = atan(sv.y, sv.x);
  float rays = pow(.5 + .5*sin(ang*11. + T*.22), 5.) * .6 + pow(.5 + .5*sin(ang*6. - T*.15), 7.) * .4;
  col += vec3(1.,.88,.86) * rays * exp(-sd*1.4) * smoothstep(-.1, .3, sv.y) * .22;

  // A few early stars in the lilac.
  vec2 sg = floor(p*90.);
  col += step(.997, hash(sg)) * smoothstep(.62, 1., uv.y) * (.5 + .5*sin(T*2. + hash(sg+3.)*30.)) * .4;

  // Banks rising from the bottom, back to front: paler and hazier far away.
  vec2 q = p + vec2(M.x*.01, 0.);
  col = bank(col, q,               .20, .07, 2.2, .028, 1., vec3(1.,.93,.88), vec3(1.,.84,.90), vec3(.86,.76,.95), .45, 0.);
  col = bank(col, q + vec2(3.1,0), .12, .09, 1.7, .042, 4., vec3(1.,.90,.84), vec3(1.,.78,.88), vec3(.80,.68,.93), .18, 0.);
  col = bank(col, q + vec2(7.7,0), .03, .10, 1.3, .06, 9., vec3(1.,.94,.90), vec3(1.,.80,.88), vec3(.74,.62,.90), .0, 0.);
  // And a bank hanging from the top, lit on its underside.
  col = bank(col, q + vec2(5.3,0), -.01, .08, 1.5, -.03, 13., vec3(1.,.88,.92), vec3(.93,.80,.96), vec3(.78,.72,.98), .15, 1.);

  gl_FragColor = vec4(col, 1.);
}
`,

  lagoon: SCENE_COMMON + `
// Nets of light on the sand: the bright edges between moving Voronoi cells.
float caustic(vec2 p, float t){
  vec2 i = floor(p), f = fract(p);
  float f1 = 9., f2 = 9.;
  for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) {
    vec2 g = vec2(float(x), float(y));
    vec2 h = hash2(i + g);
    vec2 o = g + .5 + .38*sin(t*.7 + 6.2831*h) - f;
    float d = dot(o, o);
    if (d < f1) { f2 = f1; f1 = d; } else if (d < f2) { f2 = d; }
  }
  return exp(-(sqrt(f2) - sqrt(f1)) * 9.);
}
void main(){
  vec2 uv = gl_FragCoord.xy / R;
  float asp = R.x / R.y;
  vec2 p = vec2(uv.x * asp, uv.y);

  // Depth: a sand bar shallows the lower left; it deepens to the upper right.
  // A curving sand bar along the lower left, dropping off into the deep water.
  float bar = (1. - uv.x)*.55 + (1. - uv.y)*.75 + (fbm(p*1.4 + 3.) - .5)*.45;
  float depth = smoothstep(.62, .98, 1.38 - bar) * .85 + smoothstep(.2, 1.4, 1.38 - bar) * .15;

  // Sand with long ripples.
  float rip = sin((p.x*.55 + p.y)*70. + fbm(p*4.)*9.) * .5 + .5;
  vec3 sand = vec3(.97,.90,.74) * (.90 + .10*rip) + (noise(p*300.) - .5)*.04;

  // Clear water over it: light lost to depth, the colour of the water taking over.
  vec3 absorb = exp(-depth * vec3(2.6, .85, .55) * 1.6);
  vec3 water = mix(vec3(.30,.90,.86), vec3(.0,.40,.68), smoothstep(.15, 1., depth));
  vec3 col = mix(water, sand * absorb * vec3(.92,1.,.98) + water * .15, pow(1. - depth, 1.4) * .92);
  // The lip of the drop-off, a pale line where the sand ends.
  col += vec3(.75,1.,.95) * exp(-pow((depth - .12) * 14., 2.)) * .12;

  // Sunlight focused into nets on the sand, stronger where it is shallow.
  vec2 w = p * 5. + vec2(fbm(p*2. + T*.05), fbm(p*2. - T*.04)) * 1.2 + M * .25;
  float c = caustic(w, T) * .6 + caustic(w*1.4 + 4.1, T*1.15) * .4;
  col += vec3(.85,1.,.95) * pow(c, 2.2) * pow(1. - depth, 1.5) * .42;

  // Slow cloud shadows drifting over the water.
  float cs = smoothstep(.45, .75, fbm(p*.7 + vec2(T*.015, T*.008)));
  col *= 1. - cs * .16;

  // Tiny glints where the surface catches the sun, each lasting a moment.
  vec2 gc = floor(p * 140.);
  float gh = hash(gc);
  float blink = pow(max(0., sin(T * (1.5 + 2.*gh) + gh * 60.)), 24.);
  col += vec3(1.) * step(.985, gh) * blink * .55;

  col *= 1. - .12 * pow(length(uv - .5) * 1.2, 2.);
  gl_FragColor = vec4(col, 1.);
}
`,
};

/** Six colours per scene, for the drop on the Talk page and the scene's fallback. */
const SCENE_GLOWS = {
  candy: [
    [255, 176, 205],
    [255, 214, 186],
    [206, 190, 255],
    [255, 198, 222],
    [190, 170, 240],
    [255, 232, 214],
  ],
  lagoon: [
    [64, 214, 204],
    [140, 236, 222],
    [18, 132, 170],
    [96, 200, 226],
    [240, 226, 188],
    [42, 170, 190],
  ],
  aero: [
    [90, 190, 255],
    [190, 236, 255],
    [120, 205, 60],
    [60, 150, 230],
    [210, 246, 140],
    [255, 255, 255],
  ],
};
