// The long row of trees is represented by four vertical shadow casters and
// a fifth close to the camera. In screen space the segment from light to
// scatterer is linear in k=f/z. This gives precise penumbrae at low resolution.
const TX = vec4f(1132.0,1171.0,1210.0,1320.0);
const TK = vec4f(61.0,82.0,96.5,149.0);
const TR = vec4f(9.0,11.0,18.5,23.0);
fn visibility(x:f32,k:f32,l:vec3f)->f32 {
    let t = (TK-l.z)/max(k-l.z,0.01);
    let d = abs(l.x + t*(x-l.x)-TX)-TR;
    let edge = mix(vec4f(l.z*0.085+0.85),vec4f(1.65),clamp(t,vec4f(0.0),vec4f(1.0)));
    let s = select(vec4f(1.0),smoothstep(-edge,edge,d), (t>vec4f(0.0)) & (t<vec4f(1.0)));
    let near = (376.0-l.z)/max(k-l.z,0.01);
    let side = abs(l.x+near*(x-l.x)-1763.0);
    return min(min(s.x,s.y),min(s.z,s.w))*select(1.0,smoothstep(78.0,101.0,side),near>0.0 && near<1.0);
}

fn beam(p:vec2f,k:f32,l:vec3f,air:bool)->f32 {
    let dz = k-l.z;
    if(dz<=0.0) {return 0.0;}
    let reach = FOCAL*dz/(k*l.z);
    let slope = ((p-ORIGIN)*l.z-(l.xy-ORIGIN)*k)/(FOCAL*dz+0.24*k*l.z);
    let q = slope + vec2f(0.027,-0.046);
    let vis = visibility(p.x,k,l);
    if(air) {
        let fog = exp2(-6.4*sq(q.x)-44.0*sq(q.y));
        let spot = exp2(-38.0*sq(q.x)-175.0*sq(q.y));
        return vis*(fog+1.35*spot)/(1.0+0.009*sq(reach));
    }
    let d = exp2(-0.96*sq(q.x)-5.0*sq(q.y));
    return vis*d*1.5/(1.0+0.00064*sq(reach));
}

fn integrate(p:vec2f,ground:f32,la:vec4f,lb:vec4f,amp:f32)->vec2f {
    if (amp<0.001) {return vec2f(0.0);}
    let g = 0.75*beam(p,ground,la.xyz,false)+0.25*beam(p,ground,lb.xyz,false);
    let z0 = FOCAL/max(max(ground,la.z),25.0);
    let step = z0*0.91/frame.timing.y;
    var fog = 0.0;
    // Stable interleaved sampling suppresses marching bands under slow motion.
    let shift = mix(0.33,0.67,hash12(floor(p)));
    for(var j=0; j<i32(frame.timing.y); j+=1) {
        let k = FOCAL/(z0-(f32(j)+shift)*step);
        fog += 1.5*beam(p,k,la.xyz,true)+0.50*beam(p,k,lb.xyz,true);
    }
    let phase = 1.0/(1.0+0.0000034*dot(p-la.xy,p-la.xy));
    let air = max(fog*step*0.163*phase,0.0);
    return vec2f(g*0.58,air/(1.0+air))*amp;
}

@fragment fn light_field(q:Quad)->@location(0) vec4f {
    let p = q.uv*FILM;
    let ground = max(0.0,(p.y-ORIGIN.y)/EYE);
    let a = integrate(p, ground, frame.lamps[0],frame.lamps[1],frame.power.x);
    let b = integrate(p, ground, frame.lamps[2],frame.lamps[3],frame.power.y);
    return vec4f(a.x,b.x,a.y,b.y);
}
