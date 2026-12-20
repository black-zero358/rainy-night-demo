struct Body {
    @builtin(position) pos: vec4f,
    @location(0) local: vec3f,
    @location(1) @interpolate(flat) material: f32,
    @location(2) @interpolate(flat) index: u32,
}
@vertex fn car_vertex(@location(0) vert: vec4f, @builtin(instance_index) n: u32)->Body {
    var o:Body;
    let a=frame.lamps[n*2u];
    let b=frame.lamps[n*2u+1u];
    let centre=(a.x+b.x)*0.5;
    let depth=FOCAL/a.z+vert.z*select(0.947,0.80,n==0u);
    let k=FOCAL/depth;
    let width=select(1.0,0.96,n==1u);
    let x=(centre-ORIGIN.x)/a.z + vert.x*width + vert.z*0.016;
    let p=ORIGIN+vec2f(x,1.623-vert.y)*k;
    // A full-resolution subrectangle tightly bounds both cars' paths.
    let clip=(p-vec2f(960.0,0.0))/vec2f(960.0,540.0)*vec2f(2.0,-2.0)+vec2f(-1.,1.);
    o.pos=vec4f(clip*depth,depth*depth/95.0,depth);
    o.local=vert.xyz;
    o.material=vert.w;
    o.index=n;
    return o;
}

@fragment fn car_fragment(i:Body)->@location(0) vec4f {
    let p=i.local;
    let n=normalize(cross(dpdx(p),dpdy(p)));
    if(i.index==0u && frame.timing.z<0.001){discard;}
    let wet=abs(dot(n,normalize(vec3f(-0.21,0.90,0.27))));
    let front=select(0.0,1.0,i.index==0u);
    let silver=vec3f(0.75,0.86,1.0);
    let lift=0.43+0.95*front*frame.power.y;
    let highlight=pow(wet,12.0);
    let wheelDist=min(abs(p.z-0.819),abs(p.z-3.619));
    let wheelR=length(vec2f(wheelDist,p.y-0.338));
    var paint=vec3f(0.018,0.023,0.036);
    let trim=0.072*exp2(-sq((p.y-0.31)/0.10))+
             0.057*exp2(-sq((p.y-0.67)/0.083))+
             0.014*noise(p.yz*vec2f(42.,6.));
    let flank=smoothstep(0.72,0.93,abs(p.x));
    paint+=silver*(0.07*highlight+flank*trim);
    if(i.material<0.1 && wheelR<0.36 && abs(p.x)>0.79) {discard;}
    if(i.material==1.0) {
        paint=vec3f(0.011,0.019,0.032)+silver*(0.034*highlight+0.058*flank*exp2(-sq((p.z-3.05)*2.)));
    }
    if(i.material==2.0) {
        paint=silver*(0.065+0.46*sq(sin(p.z*2.9+0.6))*flank+highlight*0.16);
    }
    if(i.material==3.0) {paint=vec3f(0.008,0.012,0.019);}
    if(i.material==4.0) {
        let spokes=0.45+0.55*cos(10.0*atan2(p.y-0.338,wheelDist+0.0001)+frame.display.z*195.0);
        paint=silver*(0.06+0.028*spokes+0.054*wheelR);
    }
    // Grazing backlight from the following vehicle catches the wet rear wing.
    let rim=exp2(-sq((p.z-4.26)*2.9))*flank;
    let spray=exp2(-sq(p.y/0.55))*flank;
    paint=paint*lift+silver*front*frame.power.y*(rim*0.82+spray*0.24);
    if(i.material==5.0 && i.index==1u) {paint=vec3f(0.81,0.025,0.047);}
    // Alpha distinguishes the two layers, allowing fog between the vehicles.
    return vec4f(paint,select(0.52,1.,i.index==0u));
}
