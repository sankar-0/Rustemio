// Liquid glass over the film: the same rounded edge and the same bending as in src/glass.rs. After https://github.com/nikdelvin/liquid-glass (MIT, Copyright (c) 2025 Nikita Stadnik).
//!PARAM ww
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
1920.0

//!PARAM wh
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
1080.0

//!PARAM soft
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
2.0

//!PARAM unit
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
1.0

//!PARAM x0
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM y0
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM w0
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM h0
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM r0
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM x1
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM y1
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM w1
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM h1
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM r1
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM x2
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM y2
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM w2
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM h2
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!PARAM r2
//!TYPE DYNAMIC float
//!MINIMUM -20000
//!MAXIMUM 20000
0.0

//!HOOK OUTPUT
//!BIND HOOKED
//!DESC liquid glass
vec4 look(vec2 p, vec2 o) {
    if (soft < 3.0) return HOOKED_tex((p - o) * HOOKED_pt);
    vec4 s = vec4(0.0);
    float n = 0.0;
    for (int i = 0; i < 24; i++) {
        float f = (float(i) + 0.5) / 24.0, t = float(i) * 2.39996;
        float w = exp(-2.0 * f);
        s += w * HOOKED_tex((p - o + sqrt(f) * soft * 2.0 * vec2(cos(t), sin(t))) * HOOKED_pt);
        n += w;
    }
    return s / n;
}
// How far light is thrown aside at x of the way in from the rim.
float cast(float x) {
    float u = 1.0 - x, v = max(1.0 - u * u * u * u, 1e-5);
    float a = atan(u * u * u * pow(v, -0.75));
    return tan(a - asin(sin(a) / 1.4)) * (6.0 + pow(v, 0.25));
}
bool pane(vec2 p, vec2 o, float x, float y, float w, float h, float rad, inout vec4 c) {
    if (w < 8.0 || p.x < x || p.y < y || p.x > x + w || p.y > y + h) return false;
    vec2 d = p - vec2(x + w * 0.5, y + h * 0.5);
    vec2 q = abs(d) - vec2(w, h) * 0.5 + rad;
    float far;
    vec2 n;
    if (q.x > 0.0 && q.y > 0.0) { far = length(q) - rad; n = normalize(q); }
    else if (q.x > q.y) { far = q.x - rad; n = vec2(1.0, 0.0); }
    else { far = q.y - rad; n = vec2(0.0, 1.0); }
    if (far > 0.0) return false;
    float s = min(w, h);
    float t = clamp(-far / min(s * 0.46, 30.0 * unit), 0.0, 1.0);
    vec2 to = -n * sign(d) * clamp(cast(t) / cast(0.0), 0.0, 1.0) * min(s * 0.62, 58.0 * unit);
    c = look(p + to, o);
    float l = dot(c.rgb, vec3(0.2126, 0.7152, 0.0722));
    // Bright scenes are held back, or the writing on the glass could not be read.
    c.rgb = clamp(mix(vec3(l), c.rgb, 1.3) * 1.08 / (1.0 + 2.4 * l), 0.0, 1.0);
    return true;
}
vec4 hook() {
    vec4 c = HOOKED_texOff(0);
    // The film stands in the middle of the window.
    vec2 o = (vec2(ww, wh) - HOOKED_size) * 0.5;
    vec2 p = HOOKED_pos * HOOKED_size + o;
    if (pane(p, o, x0, y0, w0, h0, r0, c)) return c;
    if (pane(p, o, x1, y1, w1, h1, r1, c)) return c;
    pane(p, o, x2, y2, w2, h2, r2, c);
    return c;
}
