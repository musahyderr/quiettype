// The colour-theme scenes from Quiet Type (the owner's own "Living studies" shaders,
// src/lib/qtShaderSources.ts), kept verbatim; only the TypeScript types are removed.
// Quiet Type: the three colour-theme scenes, as WebGL fragment shaders.
// Designed as "Living studies" (Cotton Candy, Blue Lagoon, Frutiger Aero) and
// kept verbatim. Each takes R (size in pixels), T (seconds) and M (pointer,
// -1..1, eased) and crops itself to keep both margins in the wide pill.



const SHADERS = {
  // Cotton Candy: A peach-lit opening between banks of spun sugar.
  candy: `// Quiet Type / Cotton Candy / Living studies
precision highp float;
uniform vec2 R;
uniform float T;
uniform vec2 M;

float sq(float x){return x*x;}
float bell(float x){return exp2(-x*x);}
float hash(vec2 p){
    vec3 q=fract(p.xyx*vec3(.1031,.1030,.0973));
    q+=dot(q,q.yzx+33.33);
    return fract((q.x+q.y)*q.z);
}
float noise2(vec2 p){
    vec2 i=floor(p), f=fract(p);
    f=f*f*(3.-2.*f);
    return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),
               mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);
}
float wash(vec2 p){
    mat2 a=mat2(1.64,1.23,-1.23,1.64);
    float v=.54*noise2(p);
    p=a*p+7.1; v+=.27*noise2(p);
    p=a*p+3.4; v+=.13*noise2(p);
    return v+.06*noise2(a*p);
}


vec3 bank(vec3 col,vec2 u,float j){
    vec2 q=u+(.006+.011*j)*M;
    float x=q.x;
    float h=.54-.18*j+(.16+.12*j)*cos(4.7*x+2.8*j-.37);
    if(j>1.5)h=.17+.13*cos(6.*x+.8)+.23*x;
    h+=.046*sin(.38*T+5.*x+j*3.);
    vec2 p=q*vec2(4.2,3.6)+vec2(7.+13.*j-(.045+.019*j)*T,1.8*j+.18*sin(.29*T+j));
    p.y+=.32*noise2(p*.8+.07*T);
    float w=wash(p), n=noise2(p*4.6+2.);
    float d=h-q.y+.49*(w-.47)+.038*(n-.5);
    float l=clamp(.5+2.7*(w-noise2(p*.96+vec2(.11,-.24)))+.28*(n-.5),0.,1.);
    vec3 shade=mix(vec3(.52,.316,.52),vec3(.98,.59,.67),.19+.59*l+.19*bell(d/.21));
    shade=mix(shade,vec3(1.,.805,.73),.73*bell((d-.033)/.105));
    shade+=vec3(.135,.12,.058)*bell((d-.006)/.033);
    col+=vec3(.105,.055,.028)*bell(d/.108);
    return mix(col,shade,smoothstep(-.045,.025,d)*(.72+.14*j));
}
vec3 paint(vec2 u){
    vec3 c=mix(vec3(1.,.725,.577),vec3(.36,.66,.79),smoothstep(.31,1.02,u.y));
    float v=wash(u*vec2(3.8,6.5)+vec2(-.033*T,.06*sin(.31*T)));
    c=mix(c,vec3(1.,.755,.82),smoothstep(.36,.69,v+.075*sin(.29*T+u.x*7.)));
    c+=vec3(.16,.12,.07)*bell((u.x-.31+.11*sin(.25*T))/.29)*bell((u.y-.66)/.32);
    c=bank(c,u,0.);c=bank(c,u,1.);
    return bank(c,u,2.);
}

void main(){
    vec2 uv=gl_FragCoord.xy/R;
    float ar=R.x/R.y;
    // Keep both margins in the pill and crop the vertical field.
    uv.y=.5+(uv.y-.5)*min(1.,1.50/ar);
    vec3 rgb=paint(uv);
    float grain=hash(gl_FragCoord.xy);
    gl_FragColor=vec4(clamp(rgb+.02*(grain-.5),0.,1.),1.);
}
`,
  // Blue Lagoon: Looking up through cool water from a sheltered cove.
  lagoon: `// Quiet Type / Blue Lagoon / Living studies
precision highp float;
uniform vec2 R;
uniform float T;
uniform vec2 M;

float sq(float x){return x*x;}
float bell(float x){return exp2(-x*x);}
float hash(vec2 p){
    vec3 q=fract(p.xyx*vec3(.1031,.1030,.0973));
    q+=dot(q,q.yzx+33.33);
    return fract((q.x+q.y)*q.z);
}
float noise2(vec2 p){
    vec2 i=floor(p), f=fract(p);
    f=f*f*(3.-2.*f);
    return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),
               mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);
}
float wash(vec2 p){
    mat2 a=mat2(1.64,1.23,-1.23,1.64);
    float v=.54*noise2(p);
    p=a*p+7.1; v+=.27*noise2(p);
    p=a*p+3.4; v+=.13*noise2(p);
    return v+.06*noise2(a*p);
}


vec3 paint(vec2 u){
    vec2 q=u+.009*M;
    float z=1.-q.y,x=q.x-.255+.21*z;
    float a=x/(.65+z)+.07*sin(.44*T)+.026*sin(5.*z+.35*T);
    float fan=noise2(vec2(12.*a,T*.095))+.55*noise2(vec2(38.*a+3.,T*.106));
    float light=bell(a*2.6);
    vec3 c=mix(vec3(.009,.112,.23),vec3(.0,.65,.65),exp2(-2.7*z)*(.6+.55*light));
    c+=vec3(.23,.46,.33)*light*(.11+.96*fan)*exp2(-1.78*z);
    vec2 p=vec2(q.x*5.,2.15/(z+.2));
    float w=wash(p+vec2(.12*T,.063*T));
    float k=noise2(p*vec2(1.5,1.)+w*3.-.116*T);
    float m=noise2(p*.84-1.9*k+.08*T);
    c+=vec3(.4,.48,.35)*exp2(-8.8*z)*(.54*w+bell((k-.55)*7.)+.52*bell((m-.49)*8.));
    for(int i=0;i<3;i++){
        float j=float(i);
        vec2 v=u+M*.009*j;
        float h=.09+.47*sq(2.*v.x-1.)-.135*j+.119*sin(5.*v.x+j*2.)+.24*(wash(v*vec2(9.,5.)+j*9.)-.5);
        vec3 reef=mix(vec3(.018,.29,.315),vec3(.005,.054,.115),j*.48);
        reef+=vec3(.01,.09,.068)*bell((h-v.y)/.048)*fan;
        c=mix(c,reef,smoothstep(-.044,.032,h-v.y)*(.54+.225*j));
    }
    vec2 v=u+.024*M;
    for(int i=0;i<7;i++){
        float j=float(i),y=v.y/(.31+.16*cos(4.*j));
        float b=(j<3.?v.x:1.-v.x)-.036*mod(j,4.)-.01;
        b-=y*(.038+.036*sin(5.*y+j+.53*T)+.029*sin(.39*T+j));
        float width=.019*max(0.,1.-sq(1.7*y-.7));
        c=mix(c,vec3(.004,.073,.104)+vec3(.0,.07,.05)*y,.78*(1.-smoothstep(-.006,.009,abs(b)-width))*(1.-smoothstep(.84,1.,y)));
    }
    return c;
}

void main(){
    vec2 uv=gl_FragCoord.xy/R;
    float ar=R.x/R.y;
    // Keep both margins in the pill and crop the vertical field.
    uv.y=.5+(uv.y-.5)*min(1.,1.50/ar);
    vec3 rgb=paint(uv);
    float grain=hash(gl_FragCoord.xy);
    gl_FragColor=vec4(clamp(rgb+.02*(grain-.5),0.,1.),1.);
}
`,
  // Frutiger Aero: Fresh air and a bead of dew on a translucent lime leaf.
  aero: `// Quiet Type / Frutiger Aero / Living studies
precision highp float;
uniform vec2 R;
uniform float T;
uniform vec2 M;

float sq(float x){return x*x;}
float bell(float x){return exp2(-x*x);}
float hash(vec2 p){
    vec3 q=fract(p.xyx*vec3(.1031,.1030,.0973));
    q+=dot(q,q.yzx+33.33);
    return fract((q.x+q.y)*q.z);
}
float noise2(vec2 p){
    vec2 i=floor(p), f=fract(p);
    f=f*f*(3.-2.*f);
    return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),
               mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);
}
float wash(vec2 p){
    mat2 a=mat2(1.64,1.23,-1.23,1.64);
    float v=.54*noise2(p);
    p=a*p+7.1; v+=.27*noise2(p);
    p=a*p+3.4; v+=.13*noise2(p);
    return v+.06*noise2(a*p);
}

vec3 dew(vec3 c,vec2 p){
    if(dot(p,p)>4.)return c;
    float r=length(p*vec2(1.+.075*p.y,1.-.045*p.x));
    vec3 b=c*(.79+.29*p.y)+vec3(.02,.09,.065);
    b+=vec3(.65,.71,.68)*bell(length((p-vec2(-.32,.46))*vec2(3.4,5.)));
    b+=vec3(.35,.42,.27)*bell((r-.82)*8.)*max(0.,-p.y);
    b+=.37*bell((r-.97)*15.);
    c*=1.-.22*bell(length(p-vec2(.13,-.28))*.95);
    return mix(c,b,1.-smoothstep(.89,1.08,r));
}

vec3 paint(vec2 u){
    vec2 q=u+.006*M;
    vec3 c=mix(vec3(.79,.96,.89),vec3(.026,.43,.73),smoothstep(.28,1.03,q.y+.09*q.x));
    float veil=wash(q*vec2(3.9,7.)+vec2(-.052*T,1.));
    c=mix(c,vec3(.87,.984,.95),.76*smoothstep(.44,.71,veil)*bell((q.y-.75)/.22));
    c+=vec3(.24,.145,.071)*bell((q.x-.23-.16*sin(.29*T))/.25)*bell((q.y-.82)/.31);
    float back=q.y-.06-.62*sq(q.x+.05)-.045*sin(.36*T+3.*q.x);
    c=mix(c,mix(vec3(.012,.51,.47),vec3(.58,.93,.53),bell((back+.09)/.17)),1.-smoothstep(-.026,.026,back));
    c+=.17*bell(back/.013);
    float blade=q.y-.19+.16*cos(3.4*q.x)-.04*sin(.45*T+q.x*4.);
    c=mix(c,vec3(.015,.58,.51)+vec3(.21,.3,.16)*bell(blade/.11),1.-smoothstep(-.012,.012,blade));
    c+=.27*bell(blade/.009);
    q=u+.024*M;
    q.y-=(.27+q.x)*.066*sin(.49*T+q.x*3.);
    q.x+=.018*sin(.32*T+q.y*3.);
    float x=q.x,h=.776-1.06*x+.13*sin(5.*x)-q.y;
    float v=h-(.28-.27*x+.055*cos(6.*x));
    float vein=sin(52.*(x+.49*v+.53*v*v)+2.*sin(8.*x));
    float sheen=bell((v+.15+.1*sin(.47*T+6.*x))/.069);
    vec3 leaf=mix(vec3(.01,.405,.28),vec3(.665,.916,.147),clamp(.48+v+.27*sin(5.*x+1.)+.23*bell(h/.12),0.,1.));
    leaf+=vec3(.15,.13,.069)*(bell(v/.012)+.57*bell((v+.03)/.07)+.32*sq(.5+.5*vein));
    leaf+=vec3(.25,.19,.14)*bell(h/.026)+vec3(.22,.18,.13)*sheen;
    vec2 r=q-vec2(.173+.009*sin(.4*T),.506+.009*cos(.4*T));
    leaf=dew(leaf,r*vec2(15.8,11.3));
    leaf=dew(leaf,(q-vec2(.263,.417))*vec2(41.,30.));
    leaf=dew(leaf,(q-vec2(.078,.57))*vec2(62.,46.));
    c=mix(c,leaf,smoothstep(-.004,.005,h));
    return c+.084*bell((h+.022)/.045);
}

void main(){
    vec2 uv=gl_FragCoord.xy/R;
    float ar=R.x/R.y;
    // Keep both margins in the pill and crop the vertical field.
    uv.y=.5+(uv.y-.5)*min(1.,1.50/ar);
    vec3 rgb=paint(uv);
    float grain=hash(gl_FragCoord.xy);
    gl_FragColor=vec4(clamp(rgb+.02*(grain-.5),0.,1.),1.);
}
`,
};

/** The recording pill's glow, six colours per scene, from the same studies. */
const SCENE_GLOWS = {
  candy: [
    [255, 150, 181],
    [255, 179, 152],
    [255, 212, 155],
    [245, 177, 199],
    [203, 146, 186],
    [166, 204, 208],
  ],
  lagoon: [
    [23, 175, 195],
    [64, 218, 198],
    [141, 238, 208],
    [87, 204, 224],
    [38, 143, 175],
    [71, 181, 167],
  ],
  aero: [
    [82, 215, 255],
    [152, 246, 234],
    [178, 234, 91],
    [91, 203, 132],
    [41, 184, 207],
    [211, 247, 145],
  ],
};
