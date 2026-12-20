@group(1) @binding(0) var atlas_sample:sampler;
@group(1) @binding(1) var glyphs:texture_2d<f32>;

struct Interface {
    @builtin(position) pos:vec4f,
    @location(0) uv:vec2f,
    @location(1) color:vec4f,
    @location(2) info:vec4f,
}
@vertex fn ui_vertex(@builtin(vertex_index) v:u32,
                     @location(0) rect:vec4f,@location(1) color:vec4f,
                     @location(2) params:vec4f)->Interface {
    let uv=vec2f(select(0.,1.,v==1u||v==4u||v==5u),select(0.,1.,v==2u||v==3u||v==5u));
    var q:Interface;
    let p=rect.xy+rect.zw*uv;
    q.pos=vec4f(p/frame.display.xy*vec2f(2.,-2.)+vec2f(-1.,1.),0.,1.);
    q.uv=uv;
    q.color=color;
    q.info=vec4f(rect.zw,params.xy);
    return q;
}
@fragment fn ui_fragment(q:Interface)->@location(0) vec4f {
    let id=q.info.w;
    var opacity=q.color.a;
    if(id<0.) {
        let half_size=q.info.xy*0.5;
        let r=min(q.info.z,min(half_size.x,half_size.y));
        let a=abs((q.uv-0.5)*q.info.xy)-half_size+r;
        let d=length(max(a,vec2f(0.)))+min(0.,max(a.x,a.y))-r;
        opacity*=clamp(0.5-d,0.,1.);
    } else {
        let offset=vec2f(id%8.,floor(id/8.));
        opacity*=textureSampleLevel(glyphs,atlas_sample,(offset+q.uv)/vec2f(8.,12.),0.).r;
    }
    return vec4f(output_rgb(q.color.rgb),opacity);
}
