// XYZ axes in board space. W holds projection, pan and depth parameters.
struct Camera {
    center: vec4f,
    right: vec4f,
    up: vec4f,
    front: vec4f,
    viewport: vec4f,
}
@group(0) @binding(0) var<uniform> camera: Camera;
struct Fragment {
    @builtin(position) pos: vec4f,
    @location(0) view: vec3f,
    @location(1) @interpolate(flat) material: u32,
}
@vertex fn vertex(@location(0) point: vec3f, @builtin(instance_index) material: u32) -> Fragment {
    let d = point - camera.center.xyz;
    let v = vec3f(dot(camera.right.xyz,d),dot(camera.up.xyz,d),dot(camera.front.xyz,d));
    let w = max(0.01,1.0-camera.center.w*v.z);
    let xy = v.xy * camera.viewport.xy + w * camera.viewport.zw;
    return Fragment(vec4f(xy, 0.5*w + camera.front.w*v.z, w),v,material);
}
@fragment fn shade(f: Fragment) -> @location(0) vec4f {
    let normal = normalize(cross(dpdx(f.view),dpdy(f.view)));
    let light = 0.50 + 0.50 * abs(dot(normal,vec3f(-0.28,0.42,0.86)));
    if ((f.material & 0x80000000u) != 0u) {
        let color = unpack4x8unorm(f.material);
        return vec4f(color.rgb * light, f32((f.material >> 24u) - 128u) / 126.0);
    }
    var rgb = vec3f(143,161,184);
    var alpha = f32(f.material >> 3u) / 65535.0;
    switch (f.material & 7u) {
        case 0u: { rgb = vec3f(127,108,63); }
        case 1u: { rgb = vec3f(221,158,69); }
        case 2u: { rgb = vec3f(8,125,95); alpha = 0.82; }
        case 3u: { rgb = vec3f(241,240,220); }
        case 5u: { rgb = vec3f(255,168,54); }
        default: {}
    }
    return vec4f(rgb * (light / 255.0),alpha);
}
