fn palm_bark(bark: vec3<f32>, uv: vec2<f32>, altitude: f32) -> vec3<f32> {
    let luma = dot(bark, vec3<f32>(0.3, 0.6, 0.1));
    let grey = mix(vec3<f32>(luma), bark, 0.18) * vec3<f32>(1.04, 1.0, 0.95);
    let wobble = sin(uv.x * 9.0) * 0.07 + sin(uv.x * 23.0 + uv.y * 5.0) * 0.04;
    let along = (uv.y + wobble) / 0.12;
    let ring = fract(along);
    let width = max(fwidth(along), 0.02);
    let scar = 1.0 - smoothstep(0.14, 0.14 + width, ring);
    let lip = smoothstep(0.72, 1.0, ring);
    let shown = 1.0 - smoothstep(0.25, 0.8, width);
    let banded = 1.0 + (lip * 0.3 - scar * 0.45) * shown - 0.04 * (1.0 - shown);
    let patches = 0.82 + 0.36 * fract(sin(floor(along) * 12.9898) * 43758.547);
    return (grey * 0.62 + vec3<f32>(0.022)) * banded * mix(1.0, patches, shown) * mix(0.7, 1.0, smoothstep(0.0, 0.5, altitude));
}
