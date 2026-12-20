// Ballistic raindrops and short-lived rebounds share a clock. Each streak
// spans a finite shutter interval in world space, truncated at the ground.
@group(1) @binding(0) var hits: sampler;
@group(1) @binding(4) var layers: texture_2d<f32>;
@group(1) @binding(6) var shafts: texture_2d<f32>;
@group(1) @binding(7) var vehicles: texture_2d<f32>;

struct Drop {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
    @location(1) intensity: vec3f,
    @location(2) film: vec3f,
}
fn random(n:u32)->f32 {
    var v=n*747796405u+2891336453u;
    v= ((v>>((v>>28u)+4u))^v)*277803737u;
    return f32((v>>22u)^v)*2.3283064365386963e-10;
}
fn ground_hit(id:u32)->vec3f {
    let x=random(id+2u);
    let layer=random(id+3u);
    let k=46.+644.*layer*layer;
    var px=2012.*x-46.;
    // Leaves and branches shed heavier water along three loose curtains.
    if (random(id+4u)<0.22) {
        let branch=select(713.,1426.,x<0.76);
        px=branch+106.*(random(id+8u)+random(id+11u)-1.);
    }
    let street=step(989.+k*2.66,px);
    return vec3f(px,ORIGIN.y+k*(EYE+street*0.11),k);
}
@vertex fn rain_vertex(@builtin(vertex_index) vert:u32,@builtin(instance_index) inst:u32)->Drop {
    let uv=vec2f(select(-1.,1.,vert==1u||vert==4u||vert==5u),
                 select(0.,1.,vert==2u||vert==3u||vert==5u));
    var o:Drop;
    let pop=inst%5u;
    let seed=(inst/5u)*24u;
    let cycle_rate=21.+floor(random(seed)*21.);
    let clock=frame.display.z/20.*cycle_rate+random(seed+1u);
    let phase=fract(clock);
    let id=seed+u32(floor(clock)%cycle_rate)*91879u;
    let hit=ground_hit(id);
    let k=hit.z;
    let delay=(phase-0.805)*20./cycle_rate;
    let drop_size=random(id+7u);
    let speed=5.45+drop_size*3.2;
    let drift=0.22*(random(id+15u)-0.54)+0.066*sin(frame.display.z*1.256637+hit.x*.007);
    let heavy=step(0.91,drop_size);
    let shutter=(0.011+0.016*random(id+9u));
    var p=hit.xy;
    var width=0.48+0.00135*k+0.19*heavy;
    var alpha=0.042+0.10*drop_size*drop_size+0.23*heavy;
    if(pop==0u){
        let age=min(0.,delay-uv.y*shutter);
        p+=vec2f(drift,speed)*k*age;
        alpha*=1.-smoothstep(0.,shutter,delay);
        alpha*=smoothstep(0.,0.052,phase);
    }else{
        // A crown of four fragments erupts on the same frame that the streak
        // reaches the ground. Gravity returns them to the wet surface.
        let seed2 = id+pop*13831u;
        let v=0.2+0.76*random(seed2);
        let az=6.283185*random(seed2+1u);
        let t=clamp(delay-uv.y*0.009,0.,0.19);
        let radius=v*t*(0.65+0.6*random(seed2+2u));
        let height=max(0.,t*(v-4.905*t));
        let local=vec3f(radius*cos(az),-height,radius*sin(az));
        let projected=(p-ORIGIN+local.xy*k)/(1.+local.z*k/FOCAL);
        p=ORIGIN+projected;
        alpha*=0.96*smoothstep(0.,0.009,delay)*(1.-smoothstep(0.08,0.155,delay))*step(0.74,drop_size);
        alpha*=1.-smoothstep(v/5.4,v/4.905,delay);
        width*=0.71;
    }
    p.x+=width*uv.x;
    let field=textureSampleLevel(shafts,hits,clamp(p/FILM,vec2f(0.),vec2f(1.)),0.);
    let energy=0.96*(field.z+field.w)+0.30*(field.x+field.y);
    let angle=0.25+0.75*bell((p-vec2f(1310.,453.))/vec2f(675.,435.));
    let rim=0.71*bell((p-vec2f(1470.,516.))/vec2f(320.,339.))+
        0.42*bell((p-vec2f(732.,612.))/vec2f(192.,364.));
    let back=max(frame.power.x,frame.power.y);
    let strength=0.052+frame.look.z*(0.45*energy*angle+0.66*rim*back);
    let tint=mix(vec3f(0.88,0.93,0.87),vec3f(0.78,0.88,1.),frame.power.y);
    o.pos=vec4f(clip_xy(p),0.0,1.0);
    if(alpha<=0.0001 || (pop>0u&&k<135.0)) {o.pos=vec4f(-3.,-3.,0.,1.);}
    o.uv=uv;
    o.intensity=tint*alpha*strength*frame.look.w*(0.41+0.59*smoothstep(270.,580.,p.y));
    o.film=vec3f(p,k);
    return o;
}
// Project a fragment in flight. Its displacement and the rolling shutter's
// tangent are both taken in world space before perspective division.
fn shard(hit:vec3f,v:vec3f,t:f32)->vec2f {
    let h=max(0.,t*(v.y-4.905*t));
    let projected=hit.xy-ORIGIN+hit.z*vec2f(v.x*t,-h);
    return ORIGIN+projected/(1.+v.z*t*hit.z/FOCAL);
}

@vertex fn splash_vertex(@location(0) drip:vec4f,@builtin(vertex_index) vert:u32,
        @builtin(instance_index) inst:u32)->Drop {
    let point=vert%6u;
    let part=vert/6u;
    let uv=vec2f(select(-1.,1.,point==1u||point==4u||point==5u),
                 select(0.,1.,point==2u||point==3u||point==5u));
    let age=frame.display.z-drip.z;
    var o:Drop;
    o.pos=vec4f(-3.,-3.,0.,1.);
    if(age< -0.61 || age>0.22) {return o;}
    let seed=inst*389u+part*13u;
    let k=(drip.y-ORIGIN.y)/EYE;
    let power=drip.w;
    let primary=part==0u;
    let fall=part<7u;
    var a=drip.xy;
    var b=a;
    var width=1.08;
    var alpha=1.;
    if(fall) {
        let offset=vec2f(58.*(random(seed)-0.5),48.*(random(seed+1u)-0.5));
        let dt=age-select(0.126*(random(seed+2u)-0.5),0.,primary);
        let velocity=vec2f((random(seed+4u)-0.63)*0.16,6.8+random(seed+3u)*1.7);
        let shutter=0.022+0.008*random(seed+5u);
        let hit=drip.xy+select(offset,vec2f(0.),primary);
        a=hit+velocity*k*min(dt-shutter,0.);
        b=hit+velocity*k*min(dt,0.);
        alpha=select(0.32+0.42*random(seed+6u),1.15,primary)*(1.-smoothstep(0.,shutter,dt));
        width+=select(0.,0.44,primary);
    } else {
        let dt=age-random(seed+6u)*0.02;
        if(dt<0. || dt>0.19) {return o;}
        let az=6.283185*random(seed);
        let velocity=(0.51+1.72*random(seed+1u))*power;
        let h=(0.27+1.86*random(seed+2u))*power;
        let v=vec3f(velocity*cos(az)-0.48,h,velocity*sin(az));
        let offset=vec2f(random(seed+7u)-0.5,random(seed+8u)-0.5)*vec2f(7.,3.);
        let hit=vec3f(drip.xy+offset,k);
        a=shard(hit,v,max(0.,dt-0.021));
        b=shard(hit,v,dt);
        alpha=(0.10+0.42*random(seed+3u))*(1.-smoothstep(0.037,0.152,dt))*
            (1.-smoothstep(0.77,1.,dt*4.905/h))*smoothstep(0.,0.017,dt);
        width=0.79+random(seed+5u)*0.65;
    }
    let delta=b-a;
    let side=vec2f(-delta.y,delta.x)*inverseSqrt(max(0.001,dot(delta,delta)));
    let p=mix(a,b,uv.y)+side*uv.x*width;
    if (alpha<0.001) {return o;}
    let field=textureSampleLevel(shafts,hits,p/FILM,0.);
    let incident=0.45*max(frame.power.x,frame.power.y)+0.68*max(field.z,field.w);
    let lit=frame.look.w*(0.008+incident*frame.look.z)*min(frame.look.x,1.33);
    o.pos=vec4f(clip_xy(p),0.,1.);
    o.uv=uv;
    o.intensity=vec3f(0.87,0.96,1.0)*lit*alpha*power;
    o.film=vec3f(p,k);
    return o;
}

@fragment fn rain_fragment(i:Drop)->@location(0) vec4f {
    let mask=textureSampleLevel(layers,hits,i.film.xy/FILM,0.);
    let car=textureSampleLevel(vehicles,hits,(i.film.xy-vec2f(960.,0.))/vec2f(960.,540.),0.);
    let blocked=mask.a*step(i.film.z,(mask.g*800.-ORIGIN.y)/EYE);
    let behind=select(0.,step(i.film.z,frame.lamps[select(2u,0u,car.a>0.77)].z),car.a>0.1 && i.film.y<540.);
    let profile=exp2(-2.8*sq(i.uv.x))*smoothstep(0.,0.18,i.uv.y)*(1.-smoothstep(0.73,1.,i.uv.y));
    let color=i.intensity*profile*(1.-blocked)*(1.-behind);
    return vec4f(select(color,color*0.46,frame.display.w>0.5),0.);
}
