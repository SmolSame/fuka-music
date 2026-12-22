// Liquid: the light on a pane of clear glass, laid over the blur and the fill that make the pane
// itself. A thin rim catches a light standing above and to the left, and answers it more faintly
// on the far side. The rim splits a little into colours, as thick glass does. Under the rim the
// edge is bevelled, so the light runs on inside for a few pixels. A second light follows the
// pointer: the rim nearest to it flares and a soft pool of light lies under it. The cover's colour
// gathers along the edges, where a real pane would carry it.
//
// params[0].xy  the pointer, in logical pixels from the top left of the pane
// params[0].z   how near the pointer is, from 0 out of reach to 1 over the pane
// params[0].w   how strong the light is, 1 on a dark theme and less on a light one
// params[1].x   how strong the shade along the far edge is
// params[1].y   1 for a pane with edges, 0 for a stretch of chrome that only takes the light
// params[1].z   1 where the rim splits light into colours
// colors[0]     the cover's colour, with no alpha for a cover without one

/// Lays `above` over `below`, both with straight alpha.
fn over(below: vec4<f32>, above: vec4<f32>) -> vec4<f32> {
    let alpha = above.a + below.a * (1.0 - above.a);
    let color = above.rgb * above.a + below.rgb * below.a * (1.0 - above.a);
    return vec4<f32>(color / max(alpha, 1e-4), alpha);
}

/// The rim at `depth` pixels inside the edge: a line a little over a pixel wide.
fn rim(depth: f32) -> f32 {
    return 1.0 - smoothstep(0.5, 1.7, abs(depth - 0.4));
}

fn shade(input: ShaderInput) -> vec4<f32> {
    let half_size = input.size * 0.5;
    let p = input.position - half_size;
    let depth = -input.distance;

    // the way out of the pane, read off how the distance to its edge changes here
    let slope = vec2<f32>(
        sd_rounded_rect(p + vec2<f32>(0.5, 0.0), half_size, input.corner_radii)
            - sd_rounded_rect(p - vec2<f32>(0.5, 0.0), half_size, input.corner_radii),
        sd_rounded_rect(p + vec2<f32>(0.0, 0.5), half_size, input.corner_radii)
            - sd_rounded_rect(p - vec2<f32>(0.0, 0.5), half_size, input.corner_radii),
    );
    let outward = slope / max(length(slope), 1e-3);
    let facing = dot(outward, vec2<f32>(-0.42, -0.9075));
    let lit = pow(max(facing, 0.0), 1.4);
    let far = pow(max(-facing, 0.0), 2.0);

    let light = input.params[0].w;
    let edged = input.params[1].y;
    let away = distance(input.position, input.params[0].xy);
    let flare = input.params[0].z * exp(-away * away / 24000.0);
    let pool = input.params[0].z * exp(-away * away / 9000.0);

    let bevel = exp(-depth / 6.0) * edged;
    let wash = exp(-depth / 22.0) * edged;

    let glow = input.colors[0];
    var color = vec4<f32>(glow.rgb, glow.a * saturate(0.07 + 0.2 * wash + 0.06 * pool + 0.1 * flare));

    let dark = input.params[1].x * exp(-depth / 9.0) * far * edged;
    color = over(color, vec4<f32>(0.0, 0.0, 0.0, dark));

    let inner = bevel * (0.13 * lit + 0.05 * far + 0.16 * flare)
        + 0.05 * (1.0 - smoothstep(0.0, 0.55, input.uv.y))
        + 0.055 * pool;
    color = over(color, vec4<f32>(1.0, 1.0, 1.0, saturate(inner * light)));

    let line = vec3<f32>(rim(depth + 0.35), rim(depth), rim(depth - 0.35)) * edged;
    let peak = max(line.r, max(line.g, line.b));
    let catching = 0.12 + 0.58 * lit + 0.24 * far + 0.6 * flare;
    let split = mix(vec3<f32>(1.0), line / max(peak, 1e-3), 0.6 * input.params[1].z);
    color = over(color, vec4<f32>(split, saturate(peak * catching * light)));
    return color;
}
