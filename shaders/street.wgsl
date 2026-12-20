@group(1) @binding(0) var wrap:sampler;
@group(1) @binding(1) var albedos:texture_2d_array<f32>;
@group(1) @binding(2) var properties:texture_2d_array<f32>;
@group(1) @binding(3) var backlit:texture_2d<f32>;
@group(2) @binding(0) var compare_depth:sampler_comparison;
@group(2) @binding(1) var shadows:texture_depth_2d;
@group(2) @binding(2) var linear_sample:sampler;
@group(2) @binding(3) var reflected:texture_2d<f32>;

@group(2) @binding(4) var contacts:texture_2d<f32>;
fn contact_uv(xz:vec2f)->vec2f {
    let extent=mix(6.4,16.,smoothstep(.3,1.4,frame.eye.y));
    return (xz-floor(frame.eye.xz*4.)*.25)/extent+.5;
}
fn contact_fade(uv:vec2f)->f32{
    return 1.-smoothstep(.40,.495,max(abs(uv.x-.5),abs(uv.y-.5)));
}
fn leaf_height(p:vec3f,centre:f32)->f32{
    let surface=select(select(0.,ROAD,centre>2.48 && centre<11.64),-.017,centre< -1.42);
    return max(0.,p.y-surface);
}
fn on_ground(p:vec3f,h:f32,i:u32)->vec2f{
    if day(){return p.xz-frame.params.xz*(h/frame.params.y);}
    let d=p-(frame.cars[i].xyz+vec3f(0.,.725,2.275));
    return p.xz+d.xz*(h/max(.13,-d.y));
}
// Height along the projected ray is monotonic for light from above.
// Reserve zero for empty texels and about 0.4 mm per step for curled leaves.
fn encode_height(h:f32)->f32{return min(1.,.14+h*10.);}
struct In {
    @location(0) p:vec3f, @location(1) n:vec4f, @location(2) uv:vec2f,
    @location(3) pose:vec4f, @location(4) size:vec4f, @location(5) tint:vec4f, @location(6) variant:vec4f,
}
struct Vertex {
    @builtin(position) pos:vec4f,
    @location(0) world_pos:vec3f,
    @location(1) normal:vec3f,
    @location(2) uv:vec2f,
    @location(3) @interpolate(flat) tint:vec4f,
    @location(4) @interpolate(flat) info:vec4f,
    @location(5) @interpolate(flat) pivot:vec4f
}
fn transform_vertex(v:In)->Vertex{
    let kind=i32(v.tint.w);
    var p=v.p*v.size.xyz;
    var n=v.n.xyz/v.size.xyz;
    let actor=u32(v.variant.x);
    if (kind==6 || kind==19) && any(v.variant.zw!=vec2f(0.)){
        p=vec3f(p.x,rotate(p.yz,v.variant.z));
        p=vec3f(rotate(p.xy,v.variant.w),p.z);
        n=vec3f(n.x,rotate(n.yz,v.variant.z));
        n=vec3f(rotate(n.xy,v.variant.w),n.z);
    }
    if actor>0u && kind==10 && v.variant.y>0. {
        let ax=vec2f(.353,select(-1.33,1.48,p.z>0.));
        let a=-frame.cars[actor-1u].z/.354;
        let yz=rotate(p.yz-ax,a)+ax;
        p=vec3f(p.x,yz);
        n=vec3f(n.x,rotate(n.yz,a));
    }
    let h=rotate(p.xz,v.pose.w);
    p=v.pose.xyz+vec3f(h.x,p.y,h.y);
    let g=rotate(n.xz,v.pose.w);
    n=normalize(vec3f(g.x,n.y,g.y));
    if actor>0u{p+=frame.cars[actor-1u].xyz;}
    if kind==7 || kind==8{
        let amp=select(.011,.046,v.size.w==6.);
        let wave=dot(p,vec3f(.83,.51,.36));
        let k=sin(time()*1.570796+wave)+.47*sin(time()*3.45575+wave*1.76);
        p.x+=amp*k*sat((p.y+.04)*4.);
        p.z+=amp*.28*sin(wave+time()*.942478);
    }
    var uv=v.uv;
    if kind==1 {uv=(p.xz+vec2f(1.42,0.))/3.08+.002;}
    if kind==2 {uv=p.xz/3.;}
    if kind==3 {uv=p.xz/2.4;}
    if kind==4 || kind==16 || kind==9 || kind==18 || kind==17{
        uv=p.xz*.55;
        if abs(n.y)<.65{uv=vec2f(select(p.x,p.z,abs(n.x)>.5),-p.y)*.53;}
    }
    var q=frame.vp*vec4f(p,1.);
    if pass_info.x==1u{q=frame.mirror*vec4f(p,1.);}
    if pass_info.x>=2u && pass_info.x<6u{
        if day(){q=frame.solar*vec4f(p,1.);}
        else{q=projector(p-head(pass_info.x-2u));}
    }
    if pass_info.x>=6u {
        var xz=p.xz;
        if pass_info.x>6u{
            xz=on_ground(p,leaf_height(p,v.pose.x),pass_info.x-7u);
        }
        q=vec4f(contact_uv(xz)*vec2f(2.,-2.)+vec2f(-1.,1.),.5,1.);
    }
    var result:Vertex;
    result.pos=q;result.world_pos=p;result.normal=n;
    result.uv=uv;result.tint=v.tint;result.info=vec4f(v.size.w,v.variant.xyz);
    result.pivot=vec4f(v.pose.xyz,v.size.z);
    return result;
}
@vertex fn world(v:In)->Vertex{return transform_vertex(v);}
@vertex fn wire_world(v:In)->Vertex{
    var edge=transform_vertex(v);
    // Offset only the lines. Coplanar line and triangle samples differ
    // slightly at a grazing angle even with identical vertex positions.
    edge.pos.z-=.000098;
    return edge;
}
fn cutout(k:i32)->bool{return k==6 || k==7 || k==8;}
@fragment fn depth_only(v:Vertex){
    let k=i32(v.tint.w);
    let dx=dpdx(v.uv);
    let dy=dpdy(v.uv);
    if (cutout(k) || k==19) && textureSampleGrad(albedos,wrap,v.uv,i32(v.info.x),dx,dy).a<.37 {discard;}
}
@fragment fn occluder(v:Vertex){
    let k=i32(v.tint.w);
    if cutout(k) && textureSampleLevel(albedos,wrap,v.uv,i32(v.info.x),1.).w<.41 {discard;}
}
@fragment fn contact(v:Vertex)->@location(0) vec4f {
    let m=textureSampleLevel(albedos,wrap,v.uv,i32(v.info.x),1.).a;
    if m<.37 {discard;}
    let h=leaf_height(v.world_pos,v.pivot.x);
    let z=encode_height(h);
    // Independent MAX blending keeps contact AO, the highest blocker
    // per car (or sun), and the overhead height of the pile in one map.
    if pass_info.x==6u {return vec4f(m*exp(-h*54.),0.,0.,z);}
    return select(vec4f(0.,0.,z,0.),vec4f(0.,z,0.,0.),pass_info.x==7u);
}
fn blocked(p:vec3f,h:f32,i:u32)->f32{
    let uv=contact_uv(on_ground(p,h,i));
    let fade=contact_fade(uv);
    if fade<=0.{return 0.;}
    let tex=textureSampleLevel(contacts,linear_sample,uv,0.);
    let upper=select(tex.g,tex.b,i==1u);
    let gap=upper-encode_height(h);
    // Between two gently curved surfaces favour contact over self-shadow acne.
    return smoothstep(.009,.046,gap)*fade;
}
fn leaf_occlusion(p:vec3f,centre:f32)->vec3f{
    let h=leaf_height(p,centre);
    if h>.08 {return vec3f(0.);}
    let u=contact_uv(p.xz);
    let pile=textureSampleLevel(contacts,linear_sample,u,0.);
    let overlap=smoothstep(.016,.082,pile.a-encode_height(h))*contact_fade(u);
    var occ=vec3f(.74*overlap,blocked(p,h,0u),0.);
    if !day(){occ.b=blocked(p,h,1u);}
    return occ;
}
fn imprint(p:vec3f)->vec3f{
    let u=contact_uv(p.xz);
    let fade=contact_fade(u);
    if fade<=0.{return vec3f(0.);}
    let px=1.36/vec2f(textureDimensions(contacts));
    let dc=textureSampleLevel(contacts,linear_sample,u,0.).rgb;
    let a=textureSampleLevel(contacts,linear_sample,u+px,0.).rgb;
    let b=textureSampleLevel(contacts,linear_sample,u-px,0.).rgb;
    let c=textureSampleLevel(contacts,linear_sample,u+px*vec2f(-1,1),0.).rgb;
    let d=textureSampleLevel(contacts,linear_sample,u+px*vec2f(1,-1),0.).rgb;
    let mask=dc*.28+(a+b+c+d)*.18;
    return vec3f(mask.r,smoothstep(vec2f(.012),vec2f(.15),mask.gb))*fade;
}
@fragment fn edges(v:Vertex)->@location(0) vec4f {
    let k=i32(v.tint.w);
    return vec4f(select(vec3f(.34,.65,.72),vec3f(1.,.69,.24),k==6),1.);
}
@fragment fn sky(q:Quad)->@location(0) vec4f{
    var d=ray(q.uv);
    if pass_info.x==1u{d.y=-d.y;}
    if frame.mode.y>0.{return vec4f(.028,.037,.050,1.);}
    return vec4f(sky_color(d),140.);
}
fn light_source(k:i32,v:Vertex)->vec3f{
    let c=v.tint.rgb;
    if k==13{return c*select(3.35,.32,day());}
    if k==10 && v.info.z==2. && !day(){
        let p=v.world_pos-v.pivot.xyz;
        let led=smoothstep(1.88,2.03,p.z)*exp2(-sq((p.y-.912)*15.))*exp2(-sq((abs(p.x)-.66)*5.));
        return vec3f(13.,.04,.008)*led;
    }
    // Use the lens area on the actual curved body for both passes. For
    // shallow views a free-standing rectangle would leave a visible gap.
    if k==10 && v.info.y>0. && !day(){
        let i=u32(v.info.y)-1u;
        let q=v.world_pos-frame.cars[i].xyz;
        let side=abs(q.x);
        let edge=smoothstep(.405,.48,side)*(1.-smoothstep(.776,.825,side));
        let front=exp2(-sq((q.y-.717-(side-.605)*.12)/.039));
        let housing=smoothstep(2.415,2.505,q.z+.66*side);
        let direction=sat(normalize(frame.eye.xyz-v.world_pos).z);
        let bulb=exp2(-sq((side-.644)*14.));
        let output=lamp_color(i*2u)*front*housing*edge*(3.+(21.+250.*bulb)*sq(direction));
        let stop=exp2(-sq((q.y-.923-(side-.7)*.145)/.043))*smoothstep(2.19,2.30,-q.z+.415*side);
        return output+vec3f(5.8,.022,.009)*stop*edge*frame.cars[i].w*frame.weather.z;
    }
    if k==12{
        let strip=fract(v.uv.x*14.+v.info.w);
        let blind=select(1.,.32,fract(v.uv.y*28.)<.22);
        let curtain=mix(.26,1.,smoothstep(.08,.26,v.uv.x)*smoothstep(.02,.27,1.-v.uv.x));
        return c*curtain*blind*(.88+.12*strip)*v.info.z*select(.36,.07,day());
    }
    return vec3f(0.);
}
fn pigment(k:i32,v:Vertex,tex:vec3f)->vec3f{
    var c=tex*v.tint.rgb;
    if k==10{
        // Body paint can vary per vehicle while glass, rims and trim remain neutral.
        let white=smoothstep(.44,.77,tex.r);
        c=tex*mix(vec3f(1.),v.tint.rgb,white);
    }
    if k==12{c=vec3f(.096,.127,.14);}
    if k==13 {c*=.37;}
    if k==4{c*=.77;}
    if k==1{c*=vec3f(.86,.926,1.04);}
    if k==2{c*=vec3f(.74,.76,.82);}
    return c*c;
}
@fragment fn reflect_scene(v:Vertex)->@location(0) vec4f{
    let tex=textureSample(albedos,wrap,v.uv,i32(v.info.x));
    let k=i32(v.tint.w);
    if (cutout(k) && tex.w<.39) || v.world_pos.y<ROAD-.01 {discard;}
    let c=pigment(k,v,tex.rgb);
    let d=distance(v.world_pos,frame.eye.xyz);
    let light=light_source(k,v);
    let radiance=c*(.72+.4*v.normal.y)*select(.057,.91,day())+min(vec3f(13.),light);
    return vec4f(mix(haze(),radiance,extinction(d)),d);
}

// Normal of the superposed capillary rings in one tile family. Centres
// are inset so both height and slope decay to zero at the cell boundary.
fn rings(p:vec2f,frequency:f32,seed:f32)->vec2f{
    let cell=floor(p);
    let r=hash22(cell+seed);
    let delta=fract(p)-(.35+.3*r);
    let radius=length(delta);
    let life=fract(time()*frequency+r.y*17.31);
    let x=radius-life*.34;
    let amp=sin(175.*x)*exp2(-sq(16.*x))*smoothstep(.0,.11,life)*(1.-life)*
        (1.-smoothstep(.285,.348,radius))*step(r.x,frame.weather.x*.76);
    return amp*delta/max(.003,radius);
}
fn tangent_normal(v:Vertex,dir:vec2f,dp1:vec3f,dp2:vec3f,dt1:vec2f,dt2:vec2f)->vec3f{
    let n=normalize(v.normal);
    let a=cross(dp2,n); let b=cross(n,dp1);
    let t=a*dt1.x+b*dt2.x;
    let bt=a*dt1.y+b*dt2.y;
    let w=inverseSqrt(max(max(dot(t,t),dot(bt,bt)),1.e-19));
    return normalize(n+(t*dir.x-bt*dir.y)*w);
}
// GGX with Smith visibility, bounded for finite headlamp area.
fn lobe(nh:f32,nv:f32,nl:f32,vh:f32,rough:f32,base:f32)->f32{
    let a=sq(rough);
    let a2=sq(a);
    let d=1.+nh*nh*(a2-1.);
    let distribution=a2/(PI*d*d+.0000002);
    let vis=.5/(nl*(nv*(1.-a)+a)+nv*(nl*(1.-a)+a)+.00001);
    let f=base+(1.-base)*pow(1.-vh,5.);
    return distribution*vis*f;
}
fn shade_lamp(p:vec3f,n:vec3f,eye:vec3f,albedo:vec3f,rough:f32,
              spec:f32,trans:f32,through:vec3f,kind:i32,glaze:f32,i:u32)->vec3f{
    let delta=p-head(i);
    if delta.z<=.015 || delta.z>65. || abs(delta.x)>delta.z*2.08 || abs(delta.y)>.68*delta.z{return vec3f(0.);}
    var visibility=shadow_test(shadows,compare_depth,p+n*.003,i);
    if visibility<=0.{return vec3f(0.);}
    let dist2=dot(delta,delta);
    let l=-delta*inverseSqrt(dist2);
    let energy=beam(delta)*visibility*(338./(dist2+.96))*exp(-.009*sqrt(dist2));
    let nv=max(.022,dot(n,eye));
    let nl=dot(n,l);
    let h=normalize(l+eye);
    let nh=sat(dot(n,h));
    let vh=sat(dot(eye,h));
    let brdf=lobe(nh,nv,sat(nl),vh,max(rough,.155),spec);
    if kind==6 {
        // Reflect on the lit side. The opposite side transmits coloured
        // light through the leaf tissue only where the local fold exposes it.
        let forward=sat(dot(l,-eye));
        let phase=.38+1.13*pow(forward,5.);
        let back=max(0.,-nl)*smoothstep(.005,.18,-nl);
        let t=through*(back*phase*trans);
        let diffuse=albedo*(sat(nl)*.23) + t;
        let scatter=diffuse*energy/(1.+.59*energy*diffuse);
        let wax=min(5.,brdf*sat(nl)*energy*.26);
        return (scatter+vec3f(wax))*lamp_color(i);
    }
    let transmitted=trans*(.21+max(0.,-nl)*1.21)*(.65+sq(sat(dot(l,-eye))));
    let diffuse=albedo*(sat(nl)+transmitted);
    // Retro-lit wet leaves preserve their pigment as the projector nears.
    let scatter=select(diffuse,diffuse/(1.+.52*diffuse*energy),trans>.0);
    let response=select(select(1.,1.3,kind==8),.38,kind==1);
    let reflection=scatter*response+vec3f(min(brdf*sat(nl),24.)*glaze);
    return energy*reflection*lamp_color(i);
}
fn street_light(d:vec3f,n:vec3f,eye:vec3f,rough:f32,spec:f32,base:vec3f)->vec3f{
    let l=normalize(d);
    let half_vec=normalize(l+eye);
    let nl=sat(dot(l,n));
    let highlight=lobe(sat(dot(n,half_vec)),max(.025,dot(n,eye)),nl,sat(dot(half_vec,eye)),max(.21,rough),spec);
    return (base*(.22+.78*nl)+min(1.3,nl*highlight)*.21)/(2.+dot(d,d));
}
fn neighborhood(p:vec3f,n:vec3f,eye:vec3f,rough:f32,spec:f32,base:vec3f)->vec3f{
    let k=round((p.z-7.)/18.);
    let x=select(-3.12,-3.53,abs(k)%2.>.5);
    let d=vec3f(x,3.25,7.+18.*k)-p;
    let e=vec3f(12.12,4.55,3.+12.*round((p.z-3.)/12.))-p;
    let amber=street_light(d,n,eye,rough,spec,base)*vec3f(1.,.61,.23)*1.6;
    let white=street_light(e,n,eye,rough,spec,base)*vec3f(.59,.83,1.)*3.15;
    return amber*(1.-smoothstep(6.,9.,abs(d.z)))+white*(1.-smoothstep(4.,6.,abs(e.z)));
}

// Reproject a probe from the reflected image. Its depth estimates the
// point on the reflected ray, including the offset between street levels.
fn environment(p:vec3f,eye:vec3f,n:vec3f,dist:f32)->vec3f{
    let r=reflect(-eye,n);
    let sky=sky_color(r);
    if frame.mode.w<=6.{return sky;}
    let probe=frame.mirror*vec4f(p+r*max(dist,2.),1.);
    let rough_uv=screen(probe);
    let d=textureSampleLevel(reflected,linear_sample,rough_uv,0.).a;
    let clip=frame.mirror*vec4f(p+r*clamp(d-dist,.24,64.),1.);
    if clip.w<.02{return sky;}
    let uv=screen(clip);
    let delta=min(uv,1.-uv);
    let weight=smoothstep(0.,.042,min(delta.x,delta.y));
    return mix(sky,textureSampleLevel(reflected,linear_sample,uv,0.).rgb,weight);
}

// A separate water interface sits above bricks and between the leaf tips.
// Colour is premultiplied. Keep the distance written by the opaque pass.
@fragment fn water_surface(v:Vertex)->@location(0) vec4f{
    let p=v.world_pos;
    let xz=p.xz;
    let street=v.info.x>.5;
    if street && (p.x<2.472 || p.x>11.639){discard;}
    if !street && (p.x< -1.41 || p.x>2.20){discard;}
    let dist=distance(frame.eye.xyz,p);
    let eye=(frame.eye.xyz-p)/dist;
    let shore=length(v.uv-.5)*2.
        +.52*(noise(xz*3.26)-.5)+.29*(noise(xz*9.3)-.5)+.11*(noise(xz*42.)-.5);
    // A crowned brick walk drains quickly. The kerb holds larger pools.
    let h=select(.494,.664,street)*wet()-shore;
    if h<=.0 {discard;}
    let weight=smoothstep(0.,.077,h)*(1.-smoothstep(16.,35.,dist));
    let q=rings(xz*3.3,1.55,.22)+rings(xz*4.7,2.0,3.31)+rings(xz*2.32,1.10,8.);
    let slope=q*.079*(1.-smoothstep(2.8,8.,dist))*min(frame.weather.x,1.);
    let wind=vec2f(sin(p.x*24.+p.z*15.+time()*3.14159),cos(p.z*29.+time()*2.51327));
    let a=slope+wind*.0035;
    let n=normalize(vec3f(a.x,1.,a.y));
    let rough=select(.146,.081,street)+.17*(1.-weight);
    if frame.mode.y==1.{return vec4f(n*.5+.5,1.);}
    if frame.mode.y==2.{return vec4f(vec3f(rough),1.);}
    let fresnel=.021+.979*pow(1.-sat(dot(n,eye)),5.);
    let occ=imprint(p);
    var out=environment(p,eye,n,dist)*fresnel;
    if !day(){
        for(var i=0u;i<4u;i++){
            let occlusion=select(occ.g,occ.b,i>1u);
            out+=shade_lamp(p,n,eye,vec3f(.002),rough,.022,0.,vec3f(0.),20,1.,i)
                *(1.-occlusion)*select(.43,1.,street);
        }
    }else{
        let l=frame.params.xyz;
        let half_dir=normalize(eye+l);
        let brdf=lobe(sat(dot(n,half_dir)),max(.022,dot(n,eye)),sat(dot(n,l)),sat(dot(eye,half_dir)),.15,.021);
        out+=vec3f(1.,.89,.72)*min(6.,brdf)*shadow_test(shadows,compare_depth,p+n*.008,0u);
    }
    let edge=(1.-smoothstep(.02,.14,h))*.012;
    let transmission=(1.-fresnel)*.68;
    return vec4f((out+COOL*edge)*(1.-.9*occ.r),1.-transmission)*weight;
}
@fragment fn shade(v:Vertex)->@location(0) vec4f{
    let p=v.world_pos;
    let k=i32(v.tint.w);
    let layer=i32(v.info.x);
    let pt=textureSample(albedos,wrap,v.uv,layer);
    let prop=textureSample(properties,wrap,v.uv,layer);
    let v1=dpdx(p);let v2=dpdy(p);let dt1=dpdx(v.uv);let dt2=dpdy(v.uv);
    let dist=length(frame.eye.xyz-p);
    let eye=(frame.eye.xyz-p)/dist;
    let ground=k==1 || k==2 || k==4 || k==18;
    let green=k==6 || k==7 || k==8;
    let skin=k==10 || k==12 || k==9;
    var base=pigment(k,v,pt.rgb);
    var rough=clamp(prop.b,.2,.96);
    var normal_map=(prop.rg*2.-1.)*select(1.,1.38,k==5);
    if k==1 {
        let extra=textureSampleLevel(properties,wrap,p.xz*1.63,1,clamp(log2(2.45*dist*max(.6,dist)),0.,7.));
        normal_map+=.38*(extra.rg*2.-1.);
    }
    var a=tangent_normal(v,normal_map,v1,v2,dt1,dt2);
    if dot(v.normal,eye)<0. && green{a=-a;}
    var n=a;
    let top=smoothstep(.79,.98,v.normal.y);
    let water=wet();
    var pool=0.;
    var film=0.;
    var f0=.035;
    var trans=0.;
    var through=vec3f(0.);
    var glaze=1.;
    if ground{
        let coord=p.xz;
        let low=noise(coord*vec2f(1.3,.94)+2.);
        let medium=noise(coord*5.4+.9);
        let granular=prop.r+prop.g-1.;
        let pits=.70*low+.30*medium-.29*(pt.w-.62)-granular*.13;
        let gutter=1.-smoothstep(0.,.34,min(abs(p.x-2.54),abs(p.x-11.57)));
        // The wheel paths shed water faster than the surrounding asphalt.
        let bend=.035*sin(p.z*.45);
        let lane=min(abs(p.x-4.31-bend),abs(p.x-7.52+bend));
        let track=select(0.,1.-smoothstep(.057,.24,abs(lane-.79)),k==2);
        pool=smoothstep(.645,.802,pits+.25*gutter-(1.-water)*.88)*top*water;
        film=water*sat(.55+.36*low+.22*medium+.59*(.69-pt.w));
        film*=1.-.24*track;
        pool*=1.-.91*track;
        base*=1.-.67*film;
        if k==1{
            // Damp soil in low joints and under the tree line.
            let silt=textureSampleLevel(albedos,wrap,coord*.378,2,clamp(log2(dist*1.54),0.,7.));
            let path=smoothstep(.59,1.92,abs(p.x-.25));
            let dirt=sat(.14+(.26+.28*low)*path+(.69-pt.w)*.85);
            base=mix(base,base*vec3f(1.23,1.03,.71)*(.32+silt.g*2.9),dirt);
        }
        rough=mix(rough,mix(.26,.48,sat(prop.b+pt.w-1.)),film);
        rough+=track*.058*film;
        rough=mix(rough,.105,pool);
        if k==1 {
            // Dark absorbent clay, discontinuous film, and the much rarer
            // smooth patches in depressions are separate optical states.
            let fill=smoothstep(.52,.76,pits+.046*noise(coord*13.1))*water;
            pool*=.43*fill;
            let grain=sat(.60*prop.b+.4*medium);
            rough=mix(clamp(prop.b,.48,.92),mix(.46+.23*grain,.282,fill),film);
            rough=mix(rough,.174,pool);
            glaze=mix(.12,mix(.066,.65,fill)*(.39+.97*medium),water);
            base*=mix(1.,.69,film);
        }
        var tiny=vec2f(0.);
        if dist<18. && frame.weather.x>.0 && water>.0 {
            tiny=(rings(coord*3.9,1.65,0.)+rings(coord*5.4,2.15,4.2)+rings(coord*2.73,1.1,7.))*.108;
        }
        let flat=normalize(mix(v.normal,vec3f(0.,1.,0.),pool));
        let micro=mix(a,flat,film*select(select(.35,.5,k==2),.14,k==1));
        n=normalize(mix(micro,vec3f(0.,1.,0.),pool*.975)+
          vec3f(tiny.x,0.,tiny.y)*(.23*film+pool));
        f0=mix(.041,.023,film)*mix(.18,1.,top);
    }else if green{
        // Thin leaves transmit the light on their other side. Dry edges and
        // drops on the waxy top skin have different microfacet widths.
        trans=select(.078,.34,k==8);
        if k==6{
            // The 4x4 backlit atlas is indexed by the same 16 variants
            // as the four 2x2 albedo layers. Alpha is solely for silhouette.
            let index=u32(v.info.z);
            let quadrant=vec2f(f32((index/4u)%2u),f32(index/8u));
            let tissue=textureSampleGrad(backlit,wrap,(v.uv+quadrant)*.5,dt1*.5,dt2*.5).rgb;
            // Use instance constants, not position. A falling leaf retains
            // the same absorption as it flutters through a beam.
            let pigment_variation=hash12(vec2f(v.pivot.w*1379.,v.tint.g*67.));
            let maple=index==12u || index==13u;
            let thin=select(.025+1.39*smoothstep(.27,.98,pigment_variation),
                .73+.28*pigment_variation,maple);
            trans=frame.params.w;
            through=tissue*tissue*vec3f(1.06,.59,.46)*thin;
            let gold=smoothstep(.1,.47,base.g-base.r);
            base.r+=gold*.18;
            base.b*=.86;
            film=water*sat(.97-.23*prop.b);
            let dots=fract(v.uv*93.);
            let r=dots-.48;
            let bead=(1.-smoothstep(.105,.20,length(r)))*step(.895,hash12(floor(v.uv*93.)))*water;
            n=normalize(a+vec3f(r.x,.05,r.y)*bead*2.);
            rough=mix(mix(.54,.8,prop.b),.147+.19*prop.b+.095*pigment_variation,film);
            base*=1.-.29*film;
        }else{
            rough=select(.47,.345,k==8); film=.28*water;
        }
    }else if skin{
        f0=select(.068,.17,k==9);
        rough=select(.19+.28*prop.b,.12,k==12);
        film=.65;
        if k==10 && pt.r<.39{base*=.55;}
    }else if k==5{
        base*=mix(1.,.57,water);
        glaze=.34;
        rough=clamp(rough*(1.-.35*water),.32,.9);
        let bark=textureSampleLevel(properties,wrap,p.xz*.67+vec2f(0.,-p.y*.85),15,clamp(log2(dist*1.27),0.,6.));
        n=normalize(n+(bark.r-.5)*vec3f(-n.z,0.,n.x)*.75);
    }
    if k==19 {
        rough=.085;
        n=normalize(v.normal);
        f0=.028;
        film=water;
        trans=.29;
        base=pigment(6,v,textureSampleLevel(albedos,wrap,v.uv-n.xz*.004,layer,.33).rgb);
    }
    let debug=i32(frame.mode.y);
    if debug==1{return vec4f(n*.5+.5,dist);}
    if debug==2{return vec4f(vec3f(rough),dist);}
    if debug==3{return vec4f(vec3f(1.-exp(-dist*.076)),dist);}
    if debug==5{return vec4f(.018,.024,.039,dist);}
    let nv=max(.02,dot(n,eye));
    let facing=max(0.,n.y*.5+.5);
    let light=light_source(k,v);
    let sun=frame.params.xyz;
    var ambient=vec3f(.030,.038,.052)*(.66+.67*facing);
    if day(){ambient=vec3f(.33,.41,.54)*(.37+.62*facing);}
    var occlusion=vec3f(0.);
    if ground || k==3{occlusion=imprint(p);}
    if k==6 || k==19{occlusion=leaf_occlusion(p,v.pivot.x);}
    var material=base*ambient;
    if day(){
        let occ=shadow_test(shadows,compare_depth,p+v.normal*.007,0u)*(1.-occlusion.g*.88);
        let nl=dot(n,sun);let h=normalize(eye+sun);
        let spec=lobe(sat(dot(n,h)),nv,sat(nl),sat(dot(eye,h)),max(.23,rough),f0);
        if debug==4{return vec4f(vec3f(occ),dist);}
        let scattered=select(base,through,k==6)*trans*sat(-nl);
        material+=vec3f(1.,.905,.73)*1.60*occ*(base*sat(nl)+scattered+.31*sat(nl)*spec);
        // Diffuse sky light through the open side of the canopy.
        let fill=normalize(vec3f(.78,.31,-.32));
        material+=vec3f(.32,.37,.43)*base*sat(dot(n,fill));
        if k==6{
            let clear=normalize(eye+fill);
            material+=COOL*.09*film*pow(sat(dot(n,clear)),32.);
        }
    }else{
        material+=neighborhood(p,n,eye,rough,f0,base);
        if k==1 {
            // Broad sky reflected by rough, damp pavers between glints.
            material+=vec3f(.006,.007,.009)*film*rough*sat(facing)*(.49+.51*pt.w);
        }
        var direct=vec3f(0.);
        for(var i=0u;i<4u;i++){
            let visibility=1.-.94*select(occlusion.g,occlusion.b,i>1u);
            let curb=select(1.,mix(.19,1.,top),k==1);
            let spec_n=select(n,normalize(mix(n,vec3f(0.,1.,0.),.77)),k==1 && top<.2);
            direct+=shade_lamp(p,spec_n,eye,base,rough,f0,trans,through,k,glaze,i)*visibility*curb;
        }
        if debug==4{
            let oc=shadow_test(shadows,compare_depth,p+v.normal*.004,0u);
            let oc2=shadow_test(shadows,compare_depth,p+v.normal*.004,1u);
            return vec4f(vec3f(oc,oc2,.5*(oc+oc2))*(1.-.94*occlusion.g),dist);
        }
        if k==6{direct=direct/(1.+.09*direct);}
        material+=direct*select(1.,1.91,k==2);
        for(var i=0u;i<2u;i++){
            let car=frame.cars[i];
            let back=p-car.xyz+vec3f(0.,-.93,2.24);
            let tail=vec3f(.97,.019,.006)*car.w*frame.weather.z/(.52+dot(back,back))*(1.-smoothstep(-.15,1.,back.z));
            material+=base*tail*(.28+.72*sat(dot(n,-normalize(back))));
            if ground{
                let side=smoothstep(.91,1.13,abs(p.x-car.x));
                material*=.12+.88*max(side,smoothstep(1.94,2.49,abs(p.z-car.z)));
            }
        }
    }
    // A mirrored scene pass supplies off-screen objects as well. Distort by
    // the actual perturbed normal; the old dry pigment still shows through.
    let fresnel=f0+(1.-f0)*pow(1.-nv,5.);
    if ground && top>.12 && film>.0{
        let reflected_light=environment(p,eye,n,dist);
        let coating=select(1.,.19+.79*pool,k==1);
        material+=reflected_light*fresnel*top*mix(.23*film,.97,pool)*coating;
    }else if skin || (green && k==6){
        let rr=reflect(-eye,n);
        let env=mix(vec3f(.006),sky_color(rr),smoothstep(-.22,.6,rr.y));
        material+=env*fresnel*select(.64,.21,k==6);
    }
    if k==19{
        let dir=reflect(-eye,n);
        let sky=sky_color(dir)*mix(.04,1.64,sat(dir.y));
        let glint=pow(sat(dot(dir,normalize(vec3f(.26,1.,-.37)))),78.);
        let rim=pow(sat(dot(n,eye)),.57);
        material*=(.31+1.12*sat(-n.z))*(.4+.6*rim);
        material+=sky*(.065+.8*fresnel)+1.4*glint*COOL;
    }
    material*=1.-.87*occlusion.r;
    return vec4f(min(material+light,vec3f(620.)),dist);
}
