//! Offline stereo overlap-add time scaling and band-limited pitch resampling.
const LIMIT:usize=4_000_000;
fn resample(x:&[[f32;2]], ratio:f64)->Option<Vec<[f32;2]>>{
    let n=(x.len() as f64/ratio).round().max(1.) as usize;
    if n>LIMIT{return None;}
    let cutoff=(1./ratio).min(1.);
    let mut out=Vec::with_capacity(n);
    for i in 0..n{
        let p=i as f64*ratio;let center=p.floor() as isize;
        let mut sum=[0.;2];let mut norm=0.;
        for j in -15..=16{
            let d=p-(center+j) as f64;
            if d.abs()>=16.{continue;}
            let a=std::f64::consts::PI*d*cutoff;
            let w=cutoff*(if a.abs()<1e-9{1.}else{a.sin()/a})*(0.5+0.5*(std::f64::consts::PI*d/16.).cos());
            let f=x[(center+j).clamp(0,x.len() as isize-1) as usize];
            for c in 0..2{sum[c]+=f[c] as f64*w;}norm+=w;
        }
        out.push(sum.map(|v|(v/norm.max(1e-9)) as f32));
    }
    Some(out)
}
pub fn transform(x:&[[f32;2]],rate:u32,duration:f64,semitones:f64)->Option<Vec<[f32;2]>>{
    if x.is_empty()||rate==0||!(0.5..=2.).contains(&duration)||!(-12. ..=12.).contains(&semitones){return None;}
    let n=(x.len() as f64*duration).round().max(1.) as usize;
    if n>LIMIT{return None;}
    if duration==1. && semitones==0.{return Some(x.to_vec());}
    let pitch=2_f64.powf(semitones/12.);
    let src=resample(x,pitch)?;
    let win=(rate as usize/40).clamp(64,2048).min(src.len());
    if win<32{return None;}
    let hop=win/2;
    let scale=n as f64/src.len() as f64;
    let mut out=vec![[0_f32;2];n];
    let mut weights=vec![0_f32;n];
    let mut pos=0;
    while pos<n{
        let expected=((pos as f64/scale).round() as usize).min(src.len()-win);
        let mut best=expected;
        if pos>0{
            let radius=(rate as usize/200).min(256);
            let mut score=f64::NEG_INFINITY;
            for k in (expected.saturating_sub(radius)..=expected.saturating_add(radius).min(src.len()-win)).step_by(4){
                let(mut dot,mut aa,mut bb)=(0.,1e-12,1e-12);
                for j in (0..hop.min(n-pos)).step_by(4){
                    if weights[pos+j]<=0.{continue;}
                    for c in 0..2{
                        let a=out[pos+j][c] as f64/weights[pos+j] as f64;
                        let b=src[k+j][c] as f64;
                        dot+=a*b;aa+=a*a;bb+=b*b;
                    }
                }
                let v=dot/(aa*bb).sqrt()-0.001*(k.abs_diff(expected) as f64/radius.max(1) as f64);
                if v>score{score=v;best=k;}
            }
        }
        for j in 0..win.min(n-pos){
            let w=(0.5-0.5*(std::f32::consts::TAU*(j as f32+0.5)/win as f32).cos()).max(0.00001);
            for c in 0..2{out[pos+j][c]+=src[best+j][c]*w;}weights[pos+j]+=w;
        }
        pos+=hop;
    }
    for (f,w) in out.iter_mut().zip(weights){for v in f{*v/=w.max(0.00001);}}
    Some(out)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn duration_and_identity(){
        let x:Vec<_>=(0..4800).map(|i|[(std::f32::consts::TAU*440.*i as f32/48000.).sin();2]).collect();
        assert_eq!(transform(&x,48000,1.,0.).unwrap(),x);
        for (d,p) in [(1.5,0.),(1.,12.),(0.5,-12.)]{
            let y=transform(&x,48000,d,p).unwrap();
            assert_eq!(y.len(),(4800.*d) as usize);
            assert!(y.iter().flatten().all(|v|v.is_finite()));
        }
    }
}
