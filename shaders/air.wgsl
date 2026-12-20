// Integrate scattering only up to the first visible surface along the ray.
// The four projectors use the same depth tests for air, rain and geometry.
@group(1) @binding(0) var cmp:sampler_comparison;
@group(1) @binding(1) var depths:texture_depth_2d;
@group(1) @binding(2) var smp:sampler;
@group(1) @binding(3) var color:texture_2d<f32>;

fn glare(p:vec3f,uv:vec2f,i:u32)->vec3f{
    let q=frame.vp*vec4f(p,1.);
    if q.w<=.02{return vec3f(0.);}
    let u=screen(q);
    if any(u<vec2f(0.))||any(u>vec2f(1.)){return vec3f(0.);}
    let d=p-frame.eye.xyz;
    let l=length(d);
    let at=textureSampleLevel(color,smp,u,0.).a;
    let visible=smoothstep(l-.23,l-.04,at);
    let a=sat(-d.z/l);
    if visible==0. || a<.1 {return vec3f(0.);}
    let delta=(uv-u)*vec2f(frame.right.w,frame.up.w)*2.;
    let r=length(delta);
    let disk=exp2(-r*43.)*.32+.037*exp2(-r*7.)+.002/(.02+sq(r*7.2));
    let streak=exp2(-abs(delta.y+delta.x*.14)*225.-abs(delta.x)*14.);
    let ghost=(uv-.5)+.69*(u-.5);
    let glint=exp(-dot(ghost,ghost)*64000.);
    return visible*lamp_color(i)*pow(a,8.)*(disk+.051*streak+glint*vec3f(.004,.065,.038))*min(2.,18./l);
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
    let visible=smoothstep(dist-.45,dist-.18,at);
    return visible*min(1.,11./dist)*(1.-smoothstep(range*.69,range,dist))*
        (exp2(-72.*r)+.15*exp2(-24.*r));
}
@fragment fn scatter(q:Quad)->@location(0) vec4f{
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
        light+=glare(lamp,q.uv,id);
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
            let phase=.39+1.54*pow(cs,5.);
            let low=exp(-sq((a.y+.10)*2.55));
            let spill=exp2(-.94*sq(a.x/max(.25,a.z)))*.47*low;
            let mist=.77+2.48*low*smoothstep(2.,17.,a.z);
            energy+=vis*phase*(illum+spill)*mist*exp(-t*.014)/(l2+3.15);
        }
        light+=amount*energy*step_size*.54*vec3f(.56,.70,1.)*frame.weather.y;
    }
    return vec4f(light,z);
}
