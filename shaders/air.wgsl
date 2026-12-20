// Integrate scattering only up to the first visible surface along the ray.
// The four projectors use the same depth tests for air, rain and geometry.
@group(1) @binding(0) var cmp:sampler_comparison;
@group(1) @binding(1) var depths:texture_depth_2d;
@group(1) @binding(2) var smp:sampler;
@group(1) @binding(3) var color:texture_2d<f32>;

struct MistVertex {
    @builtin(position) pos:vec4f,
    @location(0) uv:vec2f,
    @location(1) @interpolate(flat) lamps:vec4f
}
fn lens_edge(u:vec2f)->f32{
    let edge=min(u,1.-u);
    return smoothstep(.0,.106,min(edge.x,edge.y));
}
// Evaluate the apparent area of each headlamp, once per full-screen
// triangle vertex. A trunk may cover only a sliver of the emitting strip.
// A single test at its centre would make the entire lens flare blink.
fn lamp_coverage(i:u32)->f32{
    let p=head(i);
    let centre=frame.vp*vec4f(p,1.);
    if centre.w<=.02 || p.z>=frame.eye.z {return 0.;}
    let u=screen(centre);
    if any(abs(u-.5)>vec2f(.62)) {return 0.;}
    var seen=0.;
    for(var j=0;j<5;j++){
        for(var k=0;k<13;k++){
            let s=(vec2f(f32(k),f32(j))-vec2f(6.,2.))/vec2f(6.5,2.5);
            let offset=vec3f(s.x*.18,s.y*.066+.018*s.x*select(-1.,1.,i%2u==1u),0.);
            let q=centre+frame.vp*vec4f(offset,0.);
            if q.w<=.02 {continue;}
            let uv=screen(q);
            let z=length(p+offset-frame.eye.xyz);
            let at=textureSampleLevel(color,smp,uv,0.).a;
            seen+=lens_edge(uv)*smoothstep(z-.28,z-.055,at);
        }
    }
    return seen/65.;
}
@vertex fn mist_vertex(@builtin(vertex_index) id:u32)->MistVertex{
    let v=screen_triangle(id);
    var lamps=vec4f(0.);
    if !day() && frame.weather.z>0.{
        for(var i=0u;i<4u;i++){lamps[i]=lamp_coverage(i);}
    }
    return MistVertex(v.pos,v.uv,lamps);
}
fn glare(p:vec3f,uv:vec2f,i:u32,visible:f32)->vec3f{
    if visible<=0.{return vec3f(0.);}
    let q=frame.vp*vec4f(p,1.);
    if q.w<=.02{return vec3f(0.);}
    let u=screen(q);
    let d=p-frame.eye.xyz;
    let l=length(d);
    let a=sat(-d.z/l);
    if a<.1 {return vec3f(0.);}
    let delta=(uv-u)*vec2f(frame.right.w,frame.up.w)*2.;
    let r=length(delta);
    let disk=exp2(-r*43.)*.32+.037*exp2(-r*7.)+.002/(.02+sq(r*7.2));
    let streak=exp2(-abs(delta.y+delta.x*.14)*225.-abs(delta.x)*14.);
    let ghost=(uv-.5)+.69*(u-.5);
    let glint=exp(-dot(ghost,ghost)*64000.);
    return visible*lamp_color(i)*pow(a,8.)*(disk+.051*streak+glint*vec3f(.004,.065,.038))*min(2.7,33./l);
}
fn halo(p:vec3f,uv:vec2f,range:f32)->f32{
    let v=p-frame.eye.xyz;
    let dist=length(v);
    if dist>range {return 0.;}
    let clip=frame.vp*vec4f(p,1.);
    if clip.w<.1{return 0.;}
    let u=screen(clip);
    if any(u<vec2f(0.)) || any(u>vec2f(1.)){return 0.;}
    let relative=(uv-u)*vec2f(frame.right.w,frame.up.w)*2.;
    let r=length(relative);
    if r>.19 {return 0.;}
    let at=textureSampleLevel(color,smp,u,0.).a;
    let visible=smoothstep(dist-.45,dist-.18,at)*lens_edge(u);
    return visible*min(1.,11./dist)*(1.-smoothstep(range*.69,range,dist))*
        (exp2(-72.*r)+.15*exp2(-24.*r));
}
@fragment fn scatter(q:MistVertex)->@location(0) vec4f{
    let z=textureSampleLevel(color,smp,q.uv,0.).a;
    if day(){return vec4f(0.,0.,0.,z);}
    let origin=frame.eye.xyz;
    let d=ray(q.uv);
    let steps=i32(frame.mode.w);
    let path=min(54.,z);
    var light=vec3f(0.);
    for(var j=-2;j<=2;j++){
        let k=round((origin.z-7.)/18.)+f32(j);
        let x=select(-3.12,-3.53,abs(k)%2.>.5);
        let street=vec3f(x,3.30,7.+18.*k);
        let pole=vec3f(12.12,4.54,3.+12.*(round((origin.z-3.)/12.)+f32(j)));
        light+=vec3f(.17,.086,.024)*halo(street,q.uv,37.);
        light+=vec3f(.068,.12,.17)*halo(pole,q.uv,25.);
    }
    for(var i=0;i<2;i++){
        let side=select(-.66,.66,i>0);
        let side_light=vec3f(side,.8,0.);
        light+=vec3f(.14,.003,.001)*halo(vec3f(10.34,0.,-30.4)+side_light,q.uv,56.);
        for(var j=0u;j<2u;j++){
            let tail=frame.cars[j].xyz+vec3f(side,.92,-2.25);
            light+=vec3f(.165,.003,.001)*frame.weather.z*frame.cars[j].w*halo(tail,q.uv,37.);
        }
    }
    let jitter=hash12(floor(q.pos.xy));
    for(var id=0u;id<4u;id++){
        let lamp=head(id);
        let start=origin-lamp;
        let dir=-dot(start,d);
        let end=start+d*path;
        if max(start.z,end.z)<0. {continue;}
        light+=glare(lamp,q.uv,id,q.lamps[id]);
        if frame.weather.y<=0. {continue;}
        let amount=lamp_color(id);
        var energy=0.;
        let front=-start.z/select(d.z,.00001,abs(d.z)<.00001);
        let first=select(0.,clamp(front,0.,path),start.z<0.);
        let last=select(path,clamp(front,0.,path),end.z<0.);
        let step_size=(last-first)/f32(steps);
        for(var j=0;j<steps;j++){
            let t=first+(f32(j)+jitter)*step_size;
            let a=start+d*t;
            if a.z<.0 || abs(a.x)>a.z*2.08 || abs(a.y)>a.z*.68 || a.z>65.{continue;}
            let illum=beam(a);
            let vis=shadow_test(depths,cmp,a+lamp,id);
            let l2=dot(a,a);
            let cs=sat((dir-t)*inverseSqrt(l2+.001));
            let phase=.078+.36*pow(cs,4.)+1.70*pow(cs,11.);
            let low=exp(-sq((a.y+.19)*2.49));
            let off_axis=a.x/max(.25,a.z);
            let spill=exp2(-1.93*sq(off_axis))*.32*low;
            // Near-ground spray over the traffic lanes is caught in the
            // beams. Integrate only on the visible side of each obstacle.
            let x=lamp.x+a.x;
            let road=smoothstep(2.28,4.34,x)*(1.-smoothstep(10.,12.1,x));
            let spray=road*exp2(-sq((a.y+.19)*1.41));
            let kerb_mist=exp2(-sq((off_axis+.84)*3.9)-sq((a.y+.28)*2.94));
            let mist=.57+2.91*low*smoothstep(3.,22.,a.z)+
                (kerb_mist*1.29+spray*(.28+24.7*smoothstep(7.,33.,a.z)))*frame.weather.x;
            energy+=vis*phase*(illum+spill)*mist*exp(-t*.014)/(l2+3.15);
        }
        light+=amount*energy*step_size*.46*vec3f(.64,.78,1.)*frame.weather.y;
    }
    return vec4f(light,z);
}
