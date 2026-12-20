// Shared by WebGL 2, Metal (via type aliases), and Rune (via Naga).
// Top-left UV origin. Colors here are straight-alpha sRGB.
//
// For spheres on one plane, the front intersection along an orthographic
// ray is sqrt(r^2 - dot(p,p)). Blend the *squared* depths before taking
// the square root. Carrying the two partials gives a continuous normal
// at every join without a raymarch or finite differences.
vec3 blendSphere(vec3 body, vec2 d, float radius) {
    float z2 = radius*radius - dot(d,d);
    float h = clamp(0.5 + (z2 - body.z) / 0.48, 0.0, 1.0);
    return vec3(mix(body.xy,d,h), mix(body.z,z2,h) + 0.24*h*(1.0-h));
}

float softDot(vec2 p, float radius, float edge) {
    return 1.0-smoothstep(radius-edge, radius+edge, length(p));
}

vec3 glaze(vec3 n, vec3 tint) {
    vec3 key = normalize(vec3(-0.50,-0.76,0.48));
    float lit = clamp(dot(n,key)*0.66+0.56,0.0,1.0);
    float rim = 1.0-clamp(n.z,0.0,1.0);
    vec3 under = tint*vec3(0.40,0.49,0.67) + vec3(0.028,0.024,0.085);
    vec3 clay = mix(under,tint,lit);
    vec3 bounce = mix(tint.yzx,vec3(0.64,0.88,1.0),0.7);
    clay += bounce*(0.18*rim*rim + 0.10*max(n.y,0.0));
    float sheen = max(dot(n,normalize(vec3(-0.42,-0.62,0.77))),0.0);
    vec3 reflection = n - normalize(vec3(-0.36,-0.57,0.76));
    float streak = dot(reflection.xy,vec2(0.82,-0.57));
    float across = dot(reflection.xy,vec2(0.57,0.82));
    float gloss = exp(-streak*streak*13.0-across*across*87.0);
    vec3 side = normalize(vec3(0.91,-0.36,0.19));
    float kick = max(dot(n,side),0.0);
    return mix(clay,vec3(0.97,1.0,1.0),0.27*pow(sheen,7.0) + 0.48*gloss + 0.56*pow(kick,14.0));
}

vec3 lens(vec2 p, vec2 gaze, float lid, float edge, vec3 surface, float small) {
    float w = 0.145+0.024*small;
    float h = (0.203+0.034*small)*lid;
    vec2 eye = vec2(w,h);
    vec2 v = p / eye;
    float r = length(v);
    float aa = min(0.8,edge/w);
    vec3 n = normalize(vec3(v, sqrt(max(0.001,1.0-r*r))));
    float shine = clamp(0.68+dot(n,vec3(-0.24,-0.52,0.32)),0.0,1.0);
    vec3 enamel = mix(vec3(0.69,0.81,0.89),vec3(1.0),shine);
    vec2 iris = (v - vec2(0.25,0.205)*gaze) / vec2(0.655,0.688);
    float ir = length(iris);
    vec3 dark = mix(vec3(0.03,0.038,0.098),vec3(0.12,0.17,0.26),smoothstep(-0.05,1.0,iris.y));
    float light = softDot(iris+vec2(0.285,0.345),0.24,aa*1.6);
    float spark = softDot(iris-vec2(0.26,0.27),0.102,aa*1.6);
    dark = mix(dark,vec3(1.0),0.96*light+0.64*spark);
    vec3 glass = mix(dark,enamel,smoothstep(1.0-aa*1.5,1.0+aa*1.5,ir));
    float shadow = softDot((p-vec2(0.006,0.032))/eye,1.04,0.30+aa);
    vec3 openEye = mix(surface*(1.0-0.32*shadow),glass,1.0-smoothstep(1.0-aa,1.0+aa,r));
    float blink = softDot(vec2(max(abs(p.x)-w*0.56,0.0),p.y),0.023,edge);
    return mix(mix(surface,vec3(0.035,0.058,0.12),blink),openEye,smoothstep(0.10,0.35,lid));
}
// traits = sRGB tint + seed, frame = seconds, pixel width and cursor in [-1,1].
// activity = inspect, change, verify, respond (negative while paused).
vec4 portrait(vec2 uv, vec4 traits, vec4 frame, vec4 activity) {
    float seed = traits.w;
    float t = frame.x;
    float small = 1.0-smoothstep(40.0,95.0,frame.y);
    float edge = 1.28/max(1.0,frame.y);
    float readMode = activity.x;
    float drawMode = activity.y;
    float testMode = activity.z;
    float talk = max(activity.w,0.0);
    float sad = max(-activity.w,0.0);
    float work = clamp(readMode+drawMode+testMode,0.0,1.0);
    float breath = sin(t*2.16+seed);
    float turn = t * 3.5 + seed;
    vec2 ball = vec2(0.86*cos(turn),0.31*sin(turn)-0.20*cos(turn));

    // Brief independent glances punctuate a longer period of eye contact.
    float beat = t + seed*0.43;
    float wander = smoothstep(0.53,0.79,sin(beat*1.17-1.65));
    vec2 glance = vec2(0.78*sin(beat*0.73+0.8),-0.22+0.32*sin(beat*0.93));
    vec2 gaze = mix(frame.zw,glance,wander);
    gaze = mix(gaze,vec2(0.77*sin(4.8*t),0.30+0.19*cos(t*2.4)),readMode);
    gaze = mix(gaze,vec2(0.46*sin(5.0*t),0.52+0.13*cos(t*6.0)),drawMode);
    gaze = mix(gaze,ball,testMode);
    gaze = mix(gaze,vec2(0.0,0.53),sad);
    gaze = mix(gaze,vec2(0.0,-0.08),talk);
    float blinkTime = abs(fract((beat + 0.19*sin(t*0.9))/4.0+0.4)-0.5)*4.0;
    float lid = (0.06+0.94*smoothstep(0.01,0.096,blinkTime))*(1.0-0.14*readMode-0.12*sad);

    vec2 screen = (uv-vec2(0.5))*2.0;
    float bob = breath*0.034 + drawMode*0.038*cos(t*6.8) + talk*0.028*sin(t*9.2);
    float flex = breath*0.021 + 0.022*drawMode*cos(t*6.8)-0.060*sad;
    vec2 p = screen*vec2(1.0+flex,1.0-flex);
    p.y += bob+0.019-0.055*sad;
    p *= 1.0+0.10*work-0.052*small;

    vec3 volume = vec3(p,0.439-dot(p,p));
    float count = 5.0+floor(fract(0.37*seed)*3.0);
    for (int j = 0; j < 7; ++j) {
        float i = float(j);
        if (i < count) {
            float angle = seed + 6.2831853*i/count + 0.11*sin(t*1.4+i) + 0.16*gaze.x;
            float radius = 0.398 + 0.032*cos(2.47*i + 1.7*t + seed);
            vec2 center = vec2(cos(angle),sin(angle))*(0.437+0.025*sin(2.7*t+i));
            volume = blendSphere(volume,p-center,radius);
        }
    }
    float alpha = smoothstep(-edge,edge,volume.z);
    vec3 normal = normalize(vec3(volume.xy,sqrt(max(0.0001,volume.z))));
    vec3 shade = glaze(normal,traits.rgb);

    // The near and far lenses foreshorten as the face turns.
    vec2 face = p - vec2(0.239,0.17)*gaze;
    face.y += 0.026+0.067*face.x*gaze.x;
    float spacing = 0.188+0.025*small-0.015*abs(gaze.x);
    for (int k = 0; k < 2; ++k) {
        float side = 2.0*float(k)-1.0;
        vec2 eye = face-vec2(side*spacing,0.0);
        eye.x *= 1.0+0.10*side*gaze.x+0.076*abs(gaze.x);
        eye.y -= side*eye.x*sad*0.5;
        shade = lens(eye,gaze,lid,edge,shade,small);
    }

    // A passing bead goes behind the head on the far half of its orbit.
    if (work > 0.001) {
        vec2 delta = (screen-ball)/(0.102+0.024*small);
        float coverage = softDot(delta,1.0,edge*9.0)*work;
        coverage *= mix(1.0-alpha,1.0,smoothstep(-0.06,0.06,sin(turn)));
        vec3 bead = normalize(vec3(delta,sqrt(max(0.001,1.0-dot(delta,delta)))));
        vec3 color = mix(vec3(1.0,0.74,0.28),vec3(0.44,0.78,1.0),testMode);
        shade = mix(shade,glaze(bead,color),coverage/max(0.0001,coverage+alpha*(1.0-coverage)));
        alpha += (1.0-alpha)*coverage;
    }
    return vec4(clamp(shade,vec3(0.0),vec3(1.0)),alpha);
}
