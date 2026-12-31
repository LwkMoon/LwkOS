#version 140
// The glass of LwkDock (glass.hlsl), for KWin.
#define SAMPLE texture

uniform sampler2D texUnit;  // what is behind, sharp
uniform sampler2D softUnit; // the same, blurred
uniform vec2 size;          // of the picture, in logical pixels
uniform float radius;
uniform float pixel;        // one device pixel, in logical pixels
uniform float bend;         // how far the rim shifts what is behind it
uniform vec4 tint;          // colour, how much of it
uniform vec4 rim;           // colour, brightness
uniform vec3 cursor;        // position, strength

float distanceTo(vec2 p)
{
    vec2 q = abs(p) - (size * 0.5 - 1.0) + radius;
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

vec2 toUv(vec2 p)
{
    return vec2(p.x / size.x, 1.0 - p.y / size.y);
}

vec3 behind(vec2 p, float blur)
{
    vec2 at = toUv(p);
    return mix(SAMPLE(texUnit, at).rgb, SAMPLE(softUnit, at).rgb, blur);
}

vec4 glass(vec2 at)
{
    vec2 p = at - size * 0.5;
    float d = distanceTo(p);

    // Which way is out, from the slope of the distance.
    vec2 outward = vec2(distanceTo(p + vec2(0.5, 0.0)) - distanceTo(p - vec2(0.5, 0.0)),
                        distanceTo(p + vec2(0.0, 0.5)) - distanceTo(p - vec2(0.0, 0.5)));
    outward /= max(length(outward), 0.0001);

    // The rim works like a lens: the closer to the edge, the stronger. Red and
    // blue bend by a slightly different amount.
    float edge = clamp(1.0 + d / 15.0, 0.0, 1.0);
    float lens = edge * edge * edge;
    vec2 shift = outward * lens * bend;
    float blur = bend > 0.0 ? 1.0 - 0.8 * lens : 1.0;
    vec3 c;
    c.r = behind(at - shift * 0.92, blur).r;
    c.g = behind(at - shift, blur).g;
    c.b = behind(at - shift * 1.08, blur).b;
    c = mix(c, tint.rgb, tint.a);

    // Sheen from above, the bright line of the rim, and light under the cursor.
    float height = clamp(0.5 - p.y / size.y, 0.0, 1.0);
    c += rim.rgb * rim.a * 0.07 * height * height;
    float facing = dot(outward, vec2(-0.45, -0.893));
    float direction = 0.34 + 0.66 * pow(clamp(facing, 0.0, 1.0), 1.5) + 0.28 * pow(clamp(-facing, 0.0, 1.0), 3.0);
    float thin = 1.0 - smoothstep(0.35, 1.35, abs(d + 0.8));
    c += rim.rgb * rim.a * direction * (thin + 0.16 * lens);
    vec2 g = (at - cursor.xy) / 80.0;
    c += rim.rgb * cursor.z * exp(-dot(g, g)) * (0.10 + 0.5 * thin);

    // Half a step of noise, against bands in dark gradients.
    c += (fract(sin(dot(at, vec2(12.9898, 78.233))) * 43758.5453) - 0.5) / 255.0;

    // Past the edge the picture stays as it was.
    vec3 bare = SAMPLE(texUnit, toUv(at)).rgb;
    return vec4(mix(bare, clamp(c, 0.0, 1.0), clamp(0.5 - d / pixel, 0.0, 1.0)), 1.0);
}

in vec2 uv;

out vec4 fragColor;

void main(void)
{
    fragColor = glass(vec2(uv.x, 1.0 - uv.y) * size);
}
