// The source is a flat print. The garment provides a stationary silhouette,
// light and small displacements, independent of the artwork's position.
fn light_at(uv: vec2<f32>) -> f32 {
    let t = rune_tex0_srgb(uv);
    return mix(0.91, dot(t.rgb, vec3<f32>(0.299, 0.587, 0.114)), t.a);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let p = in.uv;
    let dx = vec2<f32>(0.006, 0.0);
    let dy = dx.yx;
    let normal = vec2<f32>(light_at(p+dx)-light_at(p-dx), light_at(p+dy)-light_at(p-dy));
    let fabric = rune_tex0_srgb(p);
    let amount = rune_param(3u);
    let uv = p + amount * 0.021 * normal;
    let ink = rune_sample_srgb(uv);
    let base = u_rune.params[0].rgb;
    let albedo = mix(base, ink.rgb, ink.a);
    let light = light_at(p);
    let shade = clamp(1.0 + 1.55*(light-0.935), 0.1, 1.12);
    let highlight = max(light-0.87,0.0) * 0.36;
    let rgb = mix(albedo, albedo*shade + (vec3<f32>(1.0)-albedo)*highlight, amount);
    return rune_from_srgb(vec4<f32>(rgb, smoothstep(0.18,0.88,fabric.a)));
}
