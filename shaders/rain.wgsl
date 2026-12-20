@group(1) @binding(0) var comp:sampler_comparison;
@group(1) @binding(1) var zmap:texture_depth_2d;

struct Drop{
    @builtin(position) pos:vec4f, @location(0) uv:vec2f,
    @location(1) @interpolate(flat) world:vec4f
}
fn surface(p:vec2f)->f32{
    var h=select(.003,ROAD+.002,p.x>2.48 && p.x<11.64);
    for(var i=0u;i<2u;i++){
        let off=p-frame.cars[i].xz;
        if abs(off.x)<.94 && abs(off.y)<2.15 {
            h+=.93+.53*(1.-smoothstep(.61,1.59,abs(off.y+.12)));
        }
    }
    return h;
}
@vertex fn drop(@builtin(vertex_index) v:u32,@builtin(instance_index) inst:u32)->Drop {
    let group=inst%32u;
    let tire=group<4u;
    let splash=group>=24u;
    let id=select(inst,inst-group+23u,splash);
    let key=vec2f(f32(id%887u),f32(id/887u));
    let seed=hash22(key+21.79);
    let r=hash22(key+7.52);
    let height=24.;
    let rate=(5.+floor(r.x*3.))*.05;
    let life=fract(time()*rate+seed.x);
    // A world-periodic emitter. Life resets on impact, so the final fall
    // frame coincides with the origin of the ballistic secondary particles.
    let span=vec2f(24.,28.);
    let origin=frame.eye.xz;
    let point=origin+(fract(vec2f(seed.y,r.y)-origin/span+.5)-.5)*span;
    let h=surface(point);
    let offset=vec3f(.031+.014*r.y,1.,.012);
    var center=vec3f(point.x,h,point.y)+offset*(1.-life)*height;
    var delta=offset*mix(.062,.205,r.x);
    var size=mix(.00068,.00165,r.y);
    var intensity=select(.51,1.14,group==23u);
    if splash {
        let age=life/rate;
        let a=hash22(key+f32(group)*3.1);
        let theta=a.x*6.283;
        let velocity=vec3f(cos(theta)*.66,.45+1.14*a.y,sin(theta)*.66);
        center=vec3f(point.x,h,point.y)+velocity*age-vec3f(0.,4.905*age*age,0.);
        delta=(velocity-vec3f(0.,9.81*age,0.))*.011;
        size=.00135+.0017*a.y;
        intensity=select(0.,2.46,center.y>h && h<.2);
    }
    if tire{
        let index=group/2u;
        let car=frame.cars[index];
        let side=select(-1.,1.,(group&1u)==1u);
        let wheel=select(-1.34,1.48,r.x>.5);
        let age=fract(time()*3.05+seed.y)*.314;
        let speed=select(8.74,8.32,index==1u);
        let v0=vec3f((.32+r.y*2.8)*side,1.69*seed.x,-speed-.21*r.y);
        center=car.xyz+vec3f(.88*side,.03,wheel)+v0*age-vec3f(0.,4.905*age*age,0.);
        delta=vec3f(v0.x,v0.y-9.81*age,v0.z+speed)*.010;
        size=.0017+.0031*r.x;
        intensity=select(0.,car.w*wet()*1.32,center.y>ROAD);
    }
    let camera=frame.eye.xyz-center;
    let dist=length(camera);
    let a=vec2f(select(-1.,1.,v==1u||v==4u||v==5u),select(-1.,1.,v==2u||v==3u||v==5u));
    let radius=max(size,dist*1.93*frame.up.w/frame.display.y);
    let side=normalize(cross(delta,camera));
    let w=smoothstep(.21,.87,dist)*(1.-smoothstep(8.7,12.,dist));
    var pos=frame.vp*vec4f(center+delta*a.y*.5+side*radius*a.x,1.);
    if intensity*w<=0. {pos=vec4f(-2.,-2.,0.,1.);}
    return Drop(pos,a,vec4f(center,intensity*w*size/radius));
}
@fragment fn rainfall(i:Drop)->@location(0) vec4f {
    var light=select(vec3f(.023,.031,.044),vec3f(.73,.8,.87),day());
    let center=i.world.xyz;
    if !day(){
        for(var j=0u;j<4u;j++){
            let d=center-head(j);
            if d.z>.1 && abs(d.x)<2.08*d.z && abs(d.y)<.68*d.z{
                light+=lamp_color(j)*beam(d)*shadow_test(zmap,comp,center,j)*124./(.7+dot(d,d));
            }
        }
    }
    let k=(1.-abs(i.uv.x))*(1.-smoothstep(.22,1.,abs(i.uv.y)));
    return vec4f(light*i.world.w*k,0.);
}
