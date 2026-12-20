@group(1) @binding(0) var linear_sampler: sampler;
@group(1) @binding(1) var night_map: texture_2d<f32>;
@group(1) @binding(2) var surface_map: texture_2d<f32>;
@group(1) @binding(3) var response_map: texture_2d<f32>;
@group(1) @binding(4) var geometry_map: texture_2d<f32>;
@group(1) @binding(5) var tail_map: texture_2d<f32>;
@group(1) @binding(6) var light_map: texture_2d<f32>;
@group(1) @binding(7) var car_map: texture_2d<f32>;
@group(2) @binding(1) var radiance_map: texture_2d<f32>;

fn sample_at(tex:texture_2d<f32>,uv:vec2f)->vec4f {
    return textureSampleLevel(tex,linear_sampler,uv,0.0);
}

fn response(k:f32,brdf:vec4f)->f32 {
    var r = mix(brdf.x,brdf.y,smoothstep(55.0,83.0,k));
    r=mix(r,brdf.z,smoothstep(78.0,106.0,k));
    r=mix(r,brdf.w,smoothstep(107.0,152.0,k));
    return r;
}

// A second, denser layer of suspended spray sits just above the paving.
// Project the near-side headlight through the trunks at this height. The
// penumbra widens with receiver distance and shrinks near the tree foot.
fn shaft(p:vec2f,l:vec4f)->f32 {
    let ty=vec4f(214.,247.,269.,349.);
    let tx=vec4f(1132.,1171.,1210.,1320.);
    let ly=l.y+0.255*l.z;
    let along=(ty-ly)/max(0.1,p.y-ly);
    let ray=abs((p.x-l.x)*along+(l.x-tx));
    let w=vec4f(10.,12.,19.,24.);
    let softness=max(vec4f(3.4),3.8+0.16*l.z*(1.0-clamp(along,vec4f(0.),vec4f(1.))));
    let behind=smoothstep(vec4f(-5.),vec4f(29.),ty-(ORIGIN.y+EYE*l.z));
    let shadow=(1.-smoothstep(w-softness,w+softness,ray))*behind*
        smoothstep(-2.0,4.0,p.y-ly)*smoothstep(ty-6.0,ty+5.,vec4f(p.y));
    let near=smoothstep(43.,56.,l.z);
    let weighted=shadow*vec4f(0.16,0.81-near*0.30,0.92-near*0.54,0.79);
    return 1.-max(max(weighted.x,weighted.y),max(weighted.z,weighted.w));
}

fn roots(p:vec2f)->f32 {
    let dx=(vec4f(p.x)-vec4f(1134.,1171.,1214.,1320.))/vec4f(23.,29.,37.,55.);
    let dy=(vec4f(p.y)-vec4f(214.,247.,269.,350.))/vec4f(9.,12.,15.,21.);
    let v=exp2(-dx*dx-dy*dy);
    let big=bell((p-vec2f(1760.,697.))/vec2f(155.,78.));
    let small=bell((p-vec2f(524.,455.))/vec2f(47.,22.));
    return 1.-0.70*max(max(max(v.x,v.y),max(v.z,v.w)),max(big,small));
}

// Sample the moving silhouette over a short exposure. The optical flow of
// approaching bodywork is radial, increasing with inverse depth.
fn moving_car(p:vec2f)->vec4f {
    let uv=(p-vec2f(960.,0.))/vec2f(960.,540.);
    if (p.x<970. || p.y>533. || p.y<84.) {return vec4f(0.);}
    let d=(p-ORIGIN)/vec2f(960.,540.);
    let shutter=(0.0021+0.015*clamp((p.x-1040.)/760.,0.,1.))*d;
    var car=vec4f(0.);
    for(var i=-3; i<=3; i+=1) {
        let offset=f32(i)/3.;
        let lens=vec2f(0.,(2.15-4.18*abs(offset))/540.);
        let v=sample_at(car_map,uv+offset*shutter+lens);
        car+=v;
    }
    return car/7.;
}

// Contact and undercarriage shadow. Parameterize rays along the wheelbase
// so the reflected road cannot show through the space between the axles.
fn undercarriage(p:vec2f,a:vec4f,b:vec4f)->f32 {
    let k=clamp((p.y-ORIGIN.y)/1.635,FOCAL/(FOCAL/a.z+3.95),1.028*a.z);
    let mid=(0.5*(a.x+b.x)-ORIGIN.x)/a.z;
    let u=abs((p.x-ORIGIN.x)/k-mid);
    let v=abs(p.y-ORIGIN.y-k*1.63)/k;
    return (1.-smoothstep(0.84,1.32,u))*(1.-smoothstep(0.02,0.36,v));
}

fn sidewalk(p:vec2f,geom:vec4f,material:vec3f,brdf:vec4f,irr:vec2f)->vec3f {
    let k1=frame.lamps[0].z;
    let k2=frame.lamps[2].z;
    let lit=frame.power.xy;
    let reach=smoothstep(180.0,680.0,p.y);
    let shine=vec2f(response(k1,brdf),response(k2,brdf));
    let weights=vec2f(0.81,0.85)*irr*1.61;
    let direct=(weights+lit*vec2f(0.06,0.055))*(shine*shine*0.99+shine*0.05);
    let soft=vec2f(0.088,0.102)*lit*shine;
    let energy=direct+soft;
    let coverage=max(energy.x,energy.y)+0.52*min(energy.x,energy.y);
    let late=1.0-smoothstep(5.86,7.28,frame.timing.x);
    let tint=mix(vec3f(1.13,1.032,0.77),vec3f(1.08,1.02,1.005),energy.y/(energy.x+energy.y+0.03));
    let arrival=smoothstep(0.28,3.4,frame.timing.x);
    let low=1.-0.41*(1.-arrival)*smoothstep(700.,1240.,p.x);
    let verge=mix(0.77,1.,smoothstep(480.,900.,p.x));
    // Curled, varnished edges of leaves catch a narrow glancing return
    // outside the broader damp-brick lobe. Preserve its yellow colour.
    let leaf=smoothstep(0.18,0.56,material.r-material.b)*smoothstep(0.32,0.92,material.r);
    let view=smoothstep(422.,602.,p.y)*smoothstep(570.,973.,p.x);
    let glints=0.46*lit.x*exp2(-sq((k1-61.)/15.4))+
        0.19*lit.y*exp2(-sq((k2-65.)/12.0))+
        0.58*lit.y*exp2(-sq((k2-249.)/48.));
    let blade=smoothstep(-0.10,0.27,material.g-material.r)*smoothstep(0.08,0.42,material.g-material.b);
    let grass=(1.-smoothstep(633.,847.,p.x))*smoothstep(369.,582.,p.y);
    let edge=smoothstep(0.38,0.88,max(material.r,material.g));
    let sheen=vec3f(0.21,0.25,0.30)*edge*(0.57+0.73*smoothstep(1.6,2.65,frame.timing.x));
    let wet_tint=tint+grass*(sheen+blade*vec3f(-0.08,0.41,0.16));
    let pavement=material*wet_tint*(coverage*mix(0.96,late,0.55*reach)*low*verge+leaf*view*glints);
    let left=1.0-smoothstep(680.0,1220.0,p.x);
    let oncoming=frame.power.x*(1.0-smoothstep(2.37,4.52,frame.timing.x));
    let backlight=oncoming*(1.14-0.51*left)+frame.power.y*0.03;
    let bg=material*(vec3f(1.07,1.09,1.14)*backlight);
    let curb=0.34*oncoming*exp2(-sq((p.y-178.0-(p.x-1220.0)*0.149)/11.0))*smoothstep(1300.,1440.,p.x);
    let sapling=bell((p-vec2f(513.,164.))/vec2f(108.0,330.0));
    return mix(bg,pavement,geom.r*(1.-0.99*sapling)) + vec3f(curb);
}

fn asphalt(p:vec2f,light:vec4f,distort:vec2f)->vec3f {
    let a=frame.power.xy;
    let d=light.xy*1.72;
    let t=frame.timing.x;
    let wet=0.85+0.10*distort.y+0.09*distort.x;
    let near=1.0-smoothstep(2.3,5.16,t);
    let far=1.0-smoothstep(4.1,6.54,t);
    let bounce=vec2f(near,far)*a;
    let gray=vec3f(0.84,0.91,0.96);
    let fill=smoothstep(1320.,1640.,p.x)*(1.-smoothstep(2.62,4.24,t));
    let texel=vec2f(p.x*0.042,p.y*0.28);
    let pothole=smoothstep(0.58,0.82,noise(texel)*0.57+noise(texel.yx*3.2)*0.43);
    let fleck=0.074*sq(pothole)*max(d.x,d.y);
    return vec3f(fleck)+wet*(gray*(0.097*d.x+0.156*bounce.x+0.036*bounce.y+0.147*fill*a.x)+
               COOL*(0.12*d.y+0.052*a.y));
}

// Mist in front of the bumper and water thrown up by the tyres merge into
// a low streak at grazing angles. Keep the headlamp cores above this band.
fn road_spray(p:vec2f,l:vec4f,r:vec4f)->f32{
    let u=(p.x-l.x)/l.z;
    let h=(p.y-mix(l.y,r.y,clamp(u/1.42,0.,1.)))/l.z;
    let near=0.54*smoothstep(-0.60,0.30,u)+0.43*smoothstep(-1.32,-0.18,u);
    let distance=exp2(-sq(max(u-1.6,0.)/3.6));
    let sheet=exp2(-sq((h-0.54-0.11*u)/0.47));
    let spray=exp2(-sq((h-0.60)/0.65)-sq((u+0.49)/0.40));
    return smoothstep(43.,91.,l.z)*(distance*near*sheet+0.43*spray);
}

fn reflected(p:vec2f,l:vec4f,distort:vec2f)->f32 {
    let dx=abs(p.x-l.x);
    if (dx>254.) {return 0.0;}
    let k=l.z;
    let y=127.+1.89*k;
    let radius=18.5+k*0.088;
    let d=p-vec2f(l.x,y);
    let width=radius*(1.08+0.51*distort.x);
    let centre=vec2f((d.x+22.*distort.y)/width,(d.y+10.*distort.x)/(28.+0.16*k));
    let trail=vec2f((d.x+28.*distort.x)/(width*1.35),d.y/(46.+0.36*k));
    let texture=0.81+0.87*distort.x+0.56*distort.y;
    return max(0.,texture)*(1.96*bell(centre)+0.32*bell(trail));
}

fn optics(p:vec2f,l:vec4f,side:f32,ice:bool,block:f32,body:f32)->vec3f {
    let d=p-l.xy;
    let r2=dot(d,d);
    let k=l.z;
    let sz=clamp(9.5+0.046*k,10.,21.);
    let core=bell(d/(sz*vec2f(1.15,1.0)));
    let brow=bell((d+vec2f(side*k*0.13,k*0.013))/(vec2f(0.152*k+3.,2.4+k*0.013)));
    let radius=1./(1.+r2/(0.28*k+238.0));
    let haze=1./(1.+r2/2450.0);
    let glow=0.71*radius+0.104*haze;
    let horizontal=exp2(-abs(d.y)*0.52-abs(d.x)*0.017);
    let flareTint=select(vec3f(1.,1.,0.67),vec3f(0.73,0.82,1.0),ice);
    let tint=select(vec3f(1.0,1.0,0.89),vec3f(0.86,0.885,1.0),ice);
    // Projectors have a short, sharply defined cutoff just above the tarmac.
    let angle=0.82*(l.y-ORIGIN.y)/(l.x-ORIGIN.x);
    let axis=d.y-angle*d.x;
    let beamwidth=6.7+0.194*max(d.x,0.);
    let shaft=exp2(-sq((axis-0.93*beamwidth)/beamwidth)-max(d.x,0.)*0.006);
    let cutoff=0.37*shaft*smoothstep(-4.,14.,d.x)*smoothstep(48.,113.,k);
    let through=(1.0-block)*body;
    var rgb=vec3f(1.05,1.04,1.)*(2.86*core+1.48*brow)*through;
    rgb+=tint*frame.look.y*(0.23*haze*through+cutoff*through+0.05*horizontal*l.w);
    rgb+=flareTint*(glow*l.w)*(0.51+frame.look.y*0.69);
    // Faint internal reflection from the phone's lens coating.
    let ghost=d-vec2f(0.22*k,-0.15*k);
    let orb=bell((ghost-vec2f(5.,-1.))/vec2f(15.,10.));
    let rim=exp2(-sq((length(ghost)-16.)/3.1));
    let stray=bell((p-FILM+l.xy)/vec2f(3.2,3.1));
    let lens=select(vec3f(0.05,0.56,0.51),vec3f(0.01,0.30,0.67),ice);
    rgb+=l.w*lens*(0.33*orb+0.104*rim*step(0.,ghost.x)+1.2*stray);
    return rgb;
}

fn finish(p:vec2f,rgb:vec3f,grain:f32)->vec3f {
    let norm=(p-FILM*0.5)/vec2f(1400.,980.);
    let vignette=1.-0.18*dot(norm,norm);
    let value=max(vec3f(0.),rgb*frame.look.w*vignette);
    // Sensor shoulder: preserve the black toe and let reflected lights clip.
    let shoulder=max(vec3f(0.),value-0.84);
    let result=min(value,vec3f(0.84))+shoulder/(1.+shoulder*5.7);
    let strength=0.006+0.024*min(0.72,result.g*2.);
    return output_rgb(clamp(result+(grain-0.5)*strength,vec3f(0.),vec3f(1.)));
}

fn flash_tint(clip_t:f32)->vec3f {
    return mix(vec3f(0.99,1.0,0.942),vec3f(1.),smoothstep(0.03,1.5,clip_t));
}

fn ambient(night:vec3f,albedo:vec3f)->vec3f {
    let exposure=1.-0.32*max(frame.power.x,frame.power.y);
    let bounce=mix(0.84,1.,frame.power.w);
    return night*night*exposure+albedo*vec3f(0.011,0.013,0.013)*bounce;
}

fn rear_marker(p:vec2f,bark:f32,t:f32)->vec3f {
    if(t<6.12 || t>7.85 || p.x<1290. || p.y>450.) {return vec3f(0.);}
    // At the passing angle the thin lamp on the rear flank is visible even
    // after both headlights have gone off screen. Project its own aperture.
    let l=frame.lamps[2];
    let r=frame.lamps[3];
    let k=FOCAL/(FOCAL/l.z+3.55);
    let side=(0.5*(l.x+r.x)-ORIGIN.x)/l.z-0.852;
    let centre=ORIGIN+vec2f(side,0.665-0.062*smoothstep(7.12,7.72,t))*k;
    let d=(p-centre)/k;
    let u=d.x+0.21*d.y;
    let core=bell(vec2f(u/0.048,d.y/0.067));
    let inner=bell(vec2f((u-0.014)/0.032,(d.y+0.021)/0.046));
    let halo=bell(d/vec2f(0.115,0.124));
    let angle=smoothstep(6.14,6.95,t)*(1.-smoothstep(7.73,7.85,t));
    return vec3f(0.96,0.016,0.074)*angle*(core*0.74+inner*0.64+halo*0.25)*(1.-bark);
}

// Separate the smooth radiance from the material term for the two lighter
// presets. A square-root encoding gives extra precision to very dark mist.
fn shade(p:vec2f,grain:f32,split:bool)->vec4f {
    let uv=p/FILM;
    let t=frame.display.z;
    let clip_t=frame.timing.x;
    let light=sample_at(light_map,uv);
    let geom=sample_at(geometry_map,uv);
    let night=select(sample_at(night_map,uv).rgb,vec3f(0.),split);
    let albedo=select(sample_at(surface_map,uv).rgb,vec3f(0.),split);
    let ret=sample_at(tail_map,uv).rgb;
    let brdf=sample_at(response_map,uv);
    let bark=geom.a;
    let kTree=max(geom.g*800.-122.,0.)/EYE;
    let road=geom.b;
    var base=ambient(night,albedo) + vec3f(0.001,0.002,0.002);
    let distant=vec2f(1109.+9.0*sin(t*0.942478),150.+1.0*sin(t*1.25664));
    let stop=bell((p-distant)/vec2f(5.3,4.7)) + bell((p-distant-vec2f(30.,-1.8))/vec2f(4.6,4.));
    let red=vec3f(1.,0.042,0.02);
    let rear=bell((p-distant-vec2f(18.,12.))/vec2f(27.,32.));
    base+=(1.-bark)*(red*(0.34*rear+0.96*stop)+vec3f(0.51*stop))*
        (0.58-0.30*cos(t*2.51327)+0.21*sin(t*4.08407));
    base+=ret.x*vec3f(0.48,0.052,0.012)*frame.power.z*frame.look.z;
    let marker=rear_marker(p,bark,clip_t)*frame.look.z;
    let rawCar=moving_car(p);
    let exists=step(962.,p.x)*step(p.y,539.);
    let front=smoothstep(0.55,0.99,rawCar.w);
    let car1=front*exists*frame.timing.z;
    let car2=smoothstep(0.01,0.52,rawCar.w)*(1.-front)*exists*frame.timing.w;
    let car=min(1.,car1+car2);
    let carTint=vec3f(0.017,0.021,0.036);
    if (frame.power.x+frame.power.y<0.001 || frame.look.z<0.001) {
        let bg=mix(base,mix(carTint,rawCar.rgb,frame.look.z),car*(1.0-bark))+marker;
        if (split) {return vec4f(sqrt(bg*0.5),0.);}
        return vec4f(finish(p,bg,grain),1.0);
    }
    let lights=frame.power.xy;
    let a=frame.lamps[0];
    let b=frame.lamps[1];
    let c=frame.lamps[2];
    let d=frame.lamps[3];
    let occlusion=vec2f(bark)*max(vec2f(step(1590.,p.x)),
        smoothstep(vec2f(-2.),vec2f(1.),vec2f(kTree)-vec2f(a.z,c.z)));
    let carMask=car1*(1.-occlusion.x)+car2*(1.-occlusion.y);
    let blocked=clamp(occlusion+vec2f(0.,car1),vec2f(0.),vec2f(1.));
    let transition=smoothstep(3.74,5.15,clip_t);
    let mid=mix(a,c,transition);
    let randomFog=noise(p/vec2f(41.,31.)+vec2f(0.,0.017*clip_t));
    let pc=p+vec2f(randomFog-0.5,grain-0.5)*6.0;
    // Where both beams are interrupted the fill light nearly vanishes. At
    // the bend, the inner edge of one lamp grazes the middle trunk instead.
    let crossing=exp2(-sq((clip_t-2.38)/0.41));
    let inner=a-vec4f(22.5,0.,0.,0.)*crossing;
    let double_shadow=1.-smoothstep(0.69,1.46,clip_t);
    let paired=shaft(pc,inner)*mix(1.,shaft(pc,b),0.69*double_shadow);
    let overlap_y=max(p.y-264.,0.);
    let central=exp2(-sq((p.x-1204.+0.086*overlap_y)/(22.+0.19*overlap_y)));
    let shadowMask=mix(paired*(1.-0.61*crossing*central*smoothstep(245.,302.,p.y)),shaft(pc,c),transition);
    let roots_mask=roots(p);
    let intensity=1.-smoothstep(3.58,4.50,clip_t)*0.66;
    let foot=roots_mask*mix(1.,shadowMask,geom.r*(1.-road)*intensity);
    let stones=(1.0-smoothstep(8.,72.,p.y-0.513*p.x+373.))*smoothstep(1220.,1340.,p.x)*(1.-road)*geom.r;
    var diffuse=sidewalk(p,geom,albedo,brdf,light.xy);
    if (road+stones>0.001) {
        let wet_uv=p/vec2f(19.,2.2);
        let wet=vec2f(noise(wet_uv*0.38),noise(wet_uv*1.5))-0.5;
        let cross=hash12(floor(p*vec2f(0.64,1.58)) + floor(t*24.)*step(0.93,grain)*frame.look.x);
        let wind=0.16*frame.look.x*sin(t*31.42+p.y);
        let bumpy=road*(brdf.x*2.-1.)*(1.-bark);
        let ripple=vec2f(wet.x+0.58*(cross-0.5)+wind+0.54*bumpy, wet.y+0.28*(grain-0.5));
        let late=lights.y*smoothstep(4.04,5.29,clip_t);
        let side=smoothstep(1440.,1840.,p.x);
        let front_light=vec3f(0.94,0.97,1.)*late*(0.17+side*0.143)*smoothstep(237.,388.,p.y);
        let distant_clamp=1.-0.51*side*(1.-smoothstep(1.61,3.3,clip_t));
        let street_light=(asphalt(p,light,ripple)*distant_clamp+front_light)*
            (1.+0.18*bumpy)+vec3f(max(0.,bumpy)*0.10)*max(lights.x,lights.y);
        let glare1=reflected(p,a,ripple)+reflected(p,b,ripple);
        let glare2=reflected(p,c,ripple)+reflected(p,d,ripple);
        let specular=glare1*lights.x*WARM + glare2*lights.y*vec3f(0.91,0.94,1.);
        let kerb=albedo*(0.86*lights.x+0.72*lights.y);
        let passed=1.-0.91*smoothstep(6.44,7.18,clip_t)*(1.-smoothstep(1615.,1850.,p.x));
        diffuse=mix(diffuse,(street_light+kerb)*passed,road)+specular*(road+stones*(0.39+0.79*albedo.g));
    }
    let radial=smoothstep(500.,1150.,p.x);
    let sky_cut=mix(0.13+0.54*radial,1.,smoothstep(185.,290.,p.y));
    let onset=0.77+0.31*smoothstep(0.32,1.48,clip_t);
    var lit=diffuse*(1.-bark*smoothstep(591.,1006.,p.x))*foot;
    let field=light.zw*0.98;
    let fog1=vec3f(0.78,0.85,0.86);
    let fog2=vec3f(0.52,0.66,1.0);
    let layered=field*mix(vec2f(1.),vec2f(0.095),blocked);
    let air=(fog1*layered.x+fog2*layered.y)*mix(0.50,0.63,transition);
    let drift=vec2f(cos(t*0.314159),sin(t*0.314159));
    let mist=0.91+0.18*noise(p*0.007+drift*2.2);
    let halo1=bell((p-a.xy)/vec2f(545.,340.));
    let halo2=bell((p-c.xy)/vec2f(465.,322.));
    let veil=vec3f(0.055,0.072,0.083)*lights.x*halo1+
             vec3f(0.051,0.075,0.152)*lights.y*halo2;
    let soft=veil*(1.-bark*0.53);
    let sweep=0.64+0.36*smoothstep(720.,1240.,p.x);
    let haze=(air+soft)*mist*sky_cut*onset*sweep;
    let dense=bell((p-mid.xy-vec2f(-111.,230.))/vec2f(343.,268.));
    let humid=vec3f(0.112,0.149,0.166)*dense*onset*geom.r*(1.-road)*shadowMask*(1.-bark)
        *lights.x*(1.-smoothstep(2.31,3.69,clip_t));
    // The far bank of mist is behind the trees. It catches both beams as
    // they round the bend, even when the lamps are occluded from the camera.
    let bank=bell((p-vec2f(a.x-69.,183.))/vec2f(471.,139.));
    let far_weight=lights.x*(1.-smoothstep(2.78,4.67,clip_t));
    let through=1.-bark*0.89;
    let distance_light=vec3f(0.197,0.215,0.253)*far_weight*
        (0.89+0.18*exp2(-sq((clip_t-0.68)/0.47)))*bank*through*
        (1.-road*0.85)*(1.-0.58*smoothstep(1280.,1550.,p.x))*mist;
    let verge=bell((p-vec2f(1420.,180.))/vec2f(283.,83.));
    let low_beam=vec3f(0.267,0.29,0.30)*lights.x*verge*through*(1.-smoothstep(0.41,2.59,clip_t));
    let approach=1.-smoothstep(1.99,2.98,clip_t);
    let green=vec3f(0.68,0.93,0.85)*lights.x*bell((p-vec2f(798.,347.))/vec2f(234.,173.));
    let oblique=vec3f(0.084,0.087,0.114)*bell((p-vec2f(1025.,450.))/vec2f(413.,300.))*
        lights.x*smoothstep(1.84,3.04,clip_t)*(1.-smoothstep(3.88,4.96,clip_t))*(1.-bark);
    let scattered=(haze+oblique+0.097*green*approach)*mix(1.,foot,0.968)+humid+
        distance_light*mix(1.,foot,0.72)+low_beam;
    let sideglow=exp2(-sq((p.x-1833.)/212.)-sq((p.y-490.)/420.))*
        (smoothstep(3.,4.59,clip_t)*(1.-smoothstep(4.67,5.55,clip_t))+
         smoothstep(5.68,7.24,clip_t)*(1.-smoothstep(7.35,7.78,clip_t)));
    let pool=vec3f(0.072,0.103,0.156)*sideglow;
    let first_ao=undercarriage(p,a,b)*frame.timing.z;
    let second_ao=undercarriage(p,c,d)*frame.timing.w;
    let shadow=max(first_ao,second_ao)*road*(1.-bark);
    let ao=1.-0.72*shadow;
    lit=lit*ao+frame.look.y*(scattered*(1.-0.48*shadow)+pool);
    let bumper=mix(a,c,car2);
    let spray=smoothstep(0.45,1.83,(p.y-ORIGIN.y)/bumper.z);
    let trim=sample_at(car_map,(p-vec2f(966.,0.))/vec2f(960.,540.));
    let rim=clamp((rawCar.a-trim.a)*1.12,0.,1.)*car1*smoothstep(0.11,0.65,(p.y-ORIGIN.y)/bumper.z)
        *(1.-smoothstep(-0.75,-0.38,(p.x-a.x)/a.z));
    let wetbody=(rawCar.rgb*0.77+rim*vec3f(0.36,0.47,0.56)*lights.y+
        frame.look.y*(vec3f(0.146,0.166,0.211)*(0.84+spray*1.28)+air*0.17+soft*0.42+distance_light*0.52))*
        (1.-0.83*smoothstep(6.18,7.38,clip_t));
    // Backlit water hangs below the bumper. Its turbulent outer boundary
    // softens the wheels while the much darker roof cuts through the haze.
    let tyre=(p-ORIGIN)/bumper.z;
    let rain_sheet=exp2(-sq((tyre.y-1.445)/0.35));
    let back_car=car1*(1.-smoothstep(98.,175.,a.z));
    let body_transmission=clamp(0.96-0.34*back_car-0.42*rain_sheet-0.22*spray*car2,0.26,1.);
    let thickness=0.67+0.23*randomFog+0.12*noise(vec2f(p.x*0.054,0.085*p.y-clip_t*1.8));
    let behind=vec3f(0.41,0.485,0.65)*car1*lights.y*thickness*
        bell((p-vec2f(a.x-0.96*a.z,ORIGIN.y+1.21*a.z))/vec2f(0.74*a.z,0.48*a.z));
    let cover=carMask*mix(1.,body_transmission,clamp(frame.look.y,0.,1.));
    lit=mix(lit,wetbody+behind*frame.look.y,cover);
    base*=1.-carMask*0.9;
    if (lights.x>0.0) {
        lit+=lights.x*(optics(p,a,-1.,false,occlusion.x,1.)+optics(p,b,1.,false,occlusion.x,1.));
    }
    if (lights.y>0.0) {
        lit+=lights.y*(optics(p,c,-1.,true,occlusion.y,1.-car1)+optics(p,d,1.,true,occlusion.y,1.-car1))*(1.-first_ao*0.61);
    }
    // In-scattering through the wake and small-angle lens diffusion continue
    // over silhouettes, unlike direct illumination received by the bark.
    let halo=bell((p-mid.xy)/vec2f(210.,166.));
    let diffuse_lens=vec3f(0.132,0.159,0.235)*halo*max(lights.x,lights.y)
        *(0.56+0.39*mid.w)*(1.-smoothstep(71.,122.,mid.z)*0.66);
    let backflash=bell((p-c.xy)/vec2f(99.,76.))*vec3f(0.38,0.46,0.67)*lights.y*
        (0.17+0.92*c.w)*(1.-smoothstep(71.,87.,c.z));
    let glimpse=bell((p-c.xy+vec2f(6.,2.))/vec2f(44.,41.))*vec3f(1.19,1.37,1.69)*
        lights.y*(0.73+0.79*c.w)*smoothstep(0.69,1.29,clip_t)*(1.-smoothstep(1.86,2.47,clip_t));
    let wake=vec3f(0.10,0.131,0.183)*lights.y*
        exp2(-sq((p.y-ORIGIN.y-c.z*1.3)/(c.z*0.94)))*smoothstep(1300.,1613.,p.x);
    let thrown=vec3f(0.37,0.397,0.423)*lights.x*road_spray(p,a,b)*smoothstep(58.,116.,a.z)+
        vec3f(0.245,0.28,0.36)*lights.y*road_spray(p,c,d)*(1.-car1);
    let sprayFog=thrown*(0.65+0.14*frame.look.x+0.13*randomFog);
    let rimEdge=1.-sample_at(geometry_map,uv+vec2f(1.45,0.)/FILM).a;
    let surface=0.014+noise(p*0.26)*0.024+rimEdge*0.127;
    let barkLight=vec3f(0.59,0.69,0.94)*surface*max(lights.x,lights.y)*bark*radial;
    let wetair=lights.y*smoothstep(4.71,5.28,clip_t)*(1.-smoothstep(5.86,6.72,clip_t));
    let trail=vec3f(0.063,0.083,0.14)*wetair*bell((p-vec2f(1705.,251.))/vec2f(493.,403.))*
        (1.-car1*(1.-occlusion.x)*0.74)*(1.-bark*0.43);
    let arc=bell((p-vec2f(1253.,188.))/vec2f(62.,72.))*vec3f(0.28,0.31,0.44)*
        lights.y*smoothstep(2.16,3.07,clip_t)*(1.-smoothstep(3.88,4.58,clip_t));
    // Small-angle scatter on the windscreen creates an extended bloom
    // when the far headlights enter a gap only a few pixels wide.
    let far_lens=bell((p-a.xy)/vec2f(43.,46.))*vec3f(0.65,0.61,0.44)*
        lights.x*(0.16+0.83*a.w)*(1.-smoothstep(0.20,1.31,clip_t));
    let tint=flash_tint(clip_t);
    lit+=barkLight+frame.look.y*(diffuse_lens+backflash+glimpse+trail+arc+far_lens+(1.-bark)*(wake*0.52+sprayFog));
    let verge_shade=1.-0.27*(1.-smoothstep(512.,1070.,p.x))*smoothstep(4.97,5.80,clip_t);
    let lateral=bell((p-vec2f(1470.,235.))/vec2f(161.,108.))*
        (0.22*lights.x*smoothstep(2.36,3.54,clip_t)*(1.-smoothstep(3.79,4.58,clip_t))+
        0.22*lights.y*smoothstep(5.03,5.67,clip_t)*(1.-smoothstep(6.13,6.67,clip_t)));
    lit*=tint*verge_shade*(1.-lateral);
    let overlap=lights.x*lights.y*smoothstep(1.95,3.92,clip_t);
    let meter=0.956-0.181*overlap-0.09*smoothstep(5.79,6.61,clip_t)+
        0.063*exp2(-sq((clip_t-1.39)/0.54))-0.086*(1.-smoothstep(0.52,1.26,clip_t))+
        0.091*smoothstep(4.01,4.77,clip_t);
    // The last sweep crosses the narrow strip of road beside the tree and
    // grazes the wet paving in the extreme foreground before fading out.
    let grazing=smoothstep(6.77,7.31,clip_t)*(1.-smoothstep(7.37,7.68,clip_t));
    let edge_flash=bell((p-vec2f(1932.,425.))/vec2f(115.,247.))*smoothstep(5.72,6.68,clip_t)*
        (1.-smoothstep(7.24,7.53,clip_t))*(1.-bark)*(1.-smoothstep(532.,648.,p.y));
    let brick=vec3f(0.92,1.02,1.14)*ret.y*grazing*1.33;
    let bark_detail=vec3f(0.166,0.115,0.143)*bark*ret.z*(0.32*lights.y+0.70*grazing);
    let fading_road=1.-0.34*smoothstep(6.64,7.00,clip_t)*bell((p-vec2f(1470.,298.))/vec2f(288.,206.));
    lit*=fading_road;
    let late=brick+bark_detail+vec3f(0.63,0.73,0.84)*edge_flash;
    let color=base+marker+(lit*meter+late)*frame.look.z;
    if (split) {
        let weight=foot*ao*(1.-cover)*meter*verge_shade*(1.-lateral)*fading_road;
        return vec4f(sqrt(max(vec3f(0.),color*0.5)),weight);
    }
    return vec4f(finish(p,color,grain),1.);
}

fn film_grain(pixel:vec2f)->f32 {
    return hash12(floor(pixel)+vec2f(floor(frame.display.z*29.93),0.0));
}

@fragment fn street(q:Quad)->@location(0) vec4f {
    return shade(film_xy(q.pos.xy),film_grain(q.pos.xy),false);
}

@fragment fn illuminate(q:Quad)->@location(0) vec4f {
    // Anchor the grid to the surveyed street instead of the moving camera.
    return shade(q.uv*FILM,film_grain(q.pos.xy),true);
}

@fragment fn resolve_street(q:Quad)->@location(0) vec4f {
    let p=film_xy(q.pos.xy);
    let uv=p/FILM;
    let field=sample_at(radiance_map,uv);
    let albedo=sample_at(surface_map,uv).rgb;
    let night=sample_at(night_map,uv).rgb;
    var rgb=ambient(night,albedo)+field.rgb*field.rgb*2.;
    if (frame.power.x+frame.power.y>=0.001 && frame.look.z>=0.001) {
        let brdf=sample_at(response_map,uv);
        let geom=sample_at(geometry_map,uv);
        let irr=sample_at(light_map,uv).xy;
        let diffuse=sidewalk(p,geom,albedo,brdf,irr);
        let kerb=albedo*(0.86*frame.power.x+0.72*frame.power.y);
        let material=mix(diffuse,kerb,geom.b)*(1.-geom.a*smoothstep(591.,1006.,p.x));
        rgb+=material*field.a*frame.look.z*flash_tint(frame.timing.x);
    }
    return vec4f(finish(p,rgb,film_grain(q.pos.xy)),1.);
}
