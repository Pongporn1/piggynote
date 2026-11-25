//! ผู้ใช้จำลอง: นิสัยคงที่ / นิสัยเปลี่ยนทุกเดือน / เงินเข้าวันที่ 20 / ซื้อก้อนใหญ่นานๆ ที / ลืมจด 25%
//! ดูว่า "ช่วง 80%" ที่สมองบอก ครอบวันเงินหมดจริงกี่ % (ควรใกล้ 80%) และวันกลางพลาดกี่วัน
use chrono::{Datelike, Duration, NaiveDate};
use piggy_core::brain::{self, Clock, World};
use piggy_core::discipline::About;
use piggy_core::model::{Kind, Tx};
use piggy_core::plan::Projection;

struct R(u64);
impl R { fn u(&mut self)->f64{ self.0^=self.0<<13; self.0^=self.0>>7; self.0^=self.0<<17; ((self.0>>11) as f64+0.5)/(1u64<<53) as f64 }
  fn n(&mut self)->f64{ let (a,b)=(self.u(),self.u()); (-2.0*a.ln()).sqrt()*(std::f64::consts::TAU*b).cos() } }

#[derive(Clone,Copy)] struct Sc { drift: f64, payday: bool, forget: f64, lumps: bool }

fn spend(r:&mut R, sc:Sc, level:f64, d:NaiveDate)->f64{
  if r.u()<0.12 {return 0.0}
  let wk = if d.weekday().num_days_from_monday()>=4 {1.35} else {0.88};
  // payday on 20th: first third after payday 1.4, last third 0.65
  let ph = if sc.payday { let p=((d.day() as i64 - 20).rem_euclid(30)) as f64/30.0; if p<0.33 {1.4} else if p<0.67 {0.95} else {0.65} } else {1.0};
  let mut v = level*wk*ph*(0.5*r.n()).exp()/(0.125f64).exp();
  if sc.lumps && r.u()<0.03 { v += level*8.0*(0.5+r.u()) }
  v.round()
}

fn run(name:&str, sc:Sc){
  let (mut inside, mut total, mut early, mut late) = (0,0,0,0);
  let mut widths=vec![]; let mut cerr=vec![];
  for seed in 1..=200u64 {
    let mut r=R(0x1234_5678 ^ seed.wrapping_mul(0x9E37_79B9));
    let start=NaiveDate::from_ymd_opt(2026,1,1).unwrap();
    let hist=120; let today=start+Duration::days(hist);
    let mut level=200.0; let mut txs=vec![];
    for i in 0..hist { let d=start+Duration::days(i); if i%30==0 && i>0 { level*=(sc.drift*r.n()).exp(); }
      let v=spend(&mut r,sc,level,d);
      if sc.payday && d.day()==20 { txs.push(Tx{id:format!("in{i}"),kind:Kind::Income,amount:9000.0,category:"salary".into(),note:None,date:d,created_at:None,source_key:None}); }
      if v>0.0 && r.u()>=sc.forget { txs.push(Tx{id:format!("{i}"),kind:Kind::Expense,amount:v,category:"food".into(),note:None,date:d,created_at:None,source_key:None}); } }
    let balance = level*55.0;
    let about=About::default();
    let m = brain::think(World{txs:&txs,clock:Clock::end_of(today),balance,recs:&[],loans:&[],planned:&[],about:&about, no_spend:&[], horizon_days:365}).unwrap();
    // truth (no paychecks added to balance: pure burn-down)
    let mut money=balance; let mut d=today; let mut lv=level; let mut k=0;
    loop { d+=Duration::days(1); k+=1; if k%30==0 { lv*=(sc.drift*r.n()).exp(); } money-=spend(&mut r,sc,lv,d); if money<0.0 {break} }
    let last=d-Duration::days(1);
    if let Projection::Until{until,..}=m.projection { cerr.push(((until-last).num_days() as f64).abs()); }
    let Some((lo,hi))=m.range else {continue};
    total+=1; widths.push((hi-lo).num_days());
    if last<lo {early+=1} else if last>hi {late+=1} else {inside+=1}
  }
  widths.sort(); cerr.sort_by(|a,b|a.total_cmp(b));
  println!("{name:<28} 80%-range hit {:>3.0}% (early {early:>2}, late {late:>2}) · median width {:>2}d · median center error {:>4.1}d",
    inside as f64*100.0/total.max(1) as f64, widths.get(widths.len()/2).copied().unwrap_or(0), cerr[cerr.len()/2]);
}

/// วัดความแม่นของสมองหมูกับผู้ใช้จำลอง 200 คนต่อแบบ — รันเองเมื่อปรับสูตร:
/// `cargo test --release --test accuracy_sim -- --ignored --nocapture`
#[test]
#[ignore]
fn eval(){
  run("steady habits", Sc{drift:0.0,payday:false,forget:0.0,lumps:false});
  run("habits drift monthly", Sc{drift:0.15,payday:false,forget:0.0,lumps:false});
  run("payday on the 20th", Sc{drift:0.05,payday:true,forget:0.0,lumps:false});
  run("big one-off buys", Sc{drift:0.05,payday:false,forget:0.0,lumps:true});
  run("forgets 25% of entries", Sc{drift:0.05,payday:false,forget:0.25,lumps:false});
}
