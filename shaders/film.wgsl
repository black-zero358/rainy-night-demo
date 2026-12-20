@group(1) @binding(0) var smp:sampler;
@group(1) @binding(1) var color:texture_2d<f32>;
@group(1) @binding(2) var air:texture_2d<f32>;
@group(1) @binding(3) var bloom:texture_2d<f32>;
fn tap(p:vec2f)->vec3f{
    return textureSampleLevel(color,smp,p,0.).rgb;
}
@fragment fn bright(q:Quad)->@location(0) vec4f{
    let px=1./vec2f(textureDimensions(color));
    let c=(tap(q.uv+px)+tap(q.uv-px)+tap(q.uv+px*vec2f(-1,1))+tap(q.uv+px*vec2f(1,-1)))*.25;
    return vec4f(clamp(c-.23,vec3f(0.),vec3f(42.)),1.);
}
fn blur(p:vec2f,dx:vec2f)->vec4f{
    var c=tap(p)*.15;
    for(var i=1;i<=6;i++){
        let t=f32(i);
        let f=exp(-t*t*.076)*.166;
        c+=f*(tap(p+dx*t)+tap(p-dx*t));
    }
    return vec4f(c,1.);
}
@fragment fn horizontal(q:Quad)->@location(0) vec4f{
    return blur(q.uv,vec2f(1./f32(textureDimensions(color).x),0.));
}
@fragment fn vertical(q:Quad)->@location(0) vec4f{
    return blur(q.uv,vec2f(0.,1./f32(textureDimensions(color).y)));
}
fn curve(x:vec3f)->vec3f{
    let c=clamp(x*(2.51*x+.03)/(x*(2.43*x+.59)+.14),vec3f(0.),vec3f(1.));
    // Linear sRGB toe keeps the texture of the dark brick and thin stems.
    return select(1.055*pow(c,vec3f(1./2.4))-.055,12.92*c,c<=vec3f(.0031308));
}
fn value(rgb:vec3f)->f32{
    let y=dot(rgb,vec3f(.2126,.7152,.0722));
    return y/(.095+y);
}
// A subpixel edge resolve for the fine stems and grazing highlights.
// Measure contrast after compressing the extended luminance range.
fn resolve(uv:vec2f,c:vec3f)->vec3f{
    if frame.mode.w<=11.{return c;}
    let step=1./vec2f(textureDimensions(color));
    let dx=step*vec2f(.66,.66);
    let dy=step*vec2f(-.66,.66);
    let nw=tap(uv-dx);let se=tap(uv+dx);
    let ne=tap(uv-dy);let sw=tap(uv+dy);
    let a=value(nw);let b=value(ne);let d=value(sw);let e=value(se);
    let centre=value(c);
    let lo=min(centre,min(min(a,b),min(d,e)));
    let hi=max(centre,max(max(a,b),max(d,e)));
    if hi-lo<max(.046,hi*.15){return c;}
    let dir=vec2f(d+e-a-b,a+d-b-e);
    let offset=clamp(dir/(.11+min(abs(dir.x),abs(dir.y))),vec2f(-3.),vec2f(3.))*step;
    let inner=(tap(uv-offset*.17)+tap(uv+offset*.17))*.5;
    let outer=inner*.5+(tap(uv-offset*.48)+tap(uv+offset*.48))*.25;
    let y=value(outer);
    let edge=select(outer,inner,y<lo || y>hi);
    let contrast=sat(abs(centre-.25*(a+b+d+e))/(hi-lo));
    let avg=.25*(nw+sw+ne+se);
    return mix(mix(c,edge,.68),min(avg,vec3f(.95)+c),contrast*contrast*.58);
}
// Focal distance follows the surface under the centre of the view. Use
// axial depth, not ray length, so the focus plane stays flat during a pan.
fn lens(uv:vec2f,centre:vec4f)->vec3f{
    if frame.eye.w==0. || frame.eye.y>1.4 {return centre.rgb;}
    let z=max(.045,centre.a*dot(ray(uv),frame.front.xyz));
    let focus=clamp(textureSampleLevel(color,smp,vec2f(.5,.545),0.).a,.065,3.);
    let aperture=(1.-smoothstep(.48,1.45,focus))*(1.-smoothstep(.8,1.4,frame.eye.y));
    let spread=abs(1./z-1./focus)*.0036*aperture;
    let radius=min(spread,.012)*frame.display.y;
    if radius<.42 {return centre.rgb;}
    var sum=centre.rgb;
    var total=1.;
    var angle=vec2f(1.,0.);
    let count=select(10,20,frame.mode.w>11.);
    for (var i=0;i<count;i++){
        angle=mat2x2f(vec2f(-.73737,.67549),vec2f(-.67549,-.73737))*angle;
        let p=uv+angle*sqrt((f32(i)+.5)/f32(count))*radius/frame.display.xy;
        let s=textureSampleLevel(color,smp,p,0.);
        let depth=s.a*dot(ray(p),frame.front.xyz);
        let weight=smoothstep(z*.74,z*.99,depth);
        sum+=min(s.rgb,vec3f(32.))*weight;
        total+=weight;
    }
    return mix(centre.rgb,sum/total,smoothstep(.42,1.25,radius));
}
@fragment fn develop(q:Quad)->@location(0) vec4f{
    let a=textureSampleLevel(color,smp,q.uv,0.);
    if frame.mode.y>0.{return vec4f(output_rgb(a.rgb),1.);}
    let r=q.uv-.5;
    let v=smoothstep(.06,.57,dot(r,r));
    let texel=1./vec2f(textureDimensions(air));
    var ins=vec3f(0.);
    var weight=0.;
    for(var i=0u;i<4u;i++){
        let offset=vec2f(f32(i&1u),f32(i>>1u))-.5;
        let t=textureSampleLevel(air,smp,q.uv+offset*texel*.95,0.);
        let w=1./(1.+sq((t.w-a.a)*1.25/max(1.,a.a*.51)));
        ins+=t.rgb*w;weight+=w;
    }
    ins/=max(weight,.0001);
    let glow=textureSampleLevel(bloom,smp,q.uv,0.).rgb;
    let sample=vec4f(resolve(q.uv,a.rgb),a.a);
    var c=mix(haze(),lens(q.uv,sample),extinction(a.w))+ins+glow*select(.098,.056,day());
    c*=frame.weather.w*select(1.12,.89,day())*(1.-.45*v);
    // Gentle low-end toe. Preserve small bright areas in otherwise dark
    // frames, rather than letting their luminance drive the whole exposure.
    if !day(){
        let peak=max(c.r,max(c.g,c.b));
        c*=mix(.662,1.,smoothstep(.003,.097,peak));
        c+=vec3f(.00048,.00054,.00065);
    }
    var out=curve(c);
    let noise_value=(hash12(floor(q.pos.xy)+floor(time()*20.))-.5);
    out+=noise_value*.009;
    return vec4f(output_rgb(out),1.);
}
