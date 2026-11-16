use chrono::{NaiveDate};
use piggy_core::{ask::{self,Intent,Period},Kind,Tx};
fn d(s:&str)->NaiveDate { NaiveDate::parse_from_str(s,"%Y-%m-%d").unwrap() }
fn tx(id:&str,date:&str,amount:f64,cat:&str,note:&str)->Tx {
    Tx{id:id.into(),date:d(date),amount,category:cat.into(),note:Some(note.into()),kind:Kind::Expense,source_key:None,created_at:None}
}
#[test] fn compares_same_weekdays_and_excludes_later_previous_week_days() {
    let t=vec![tx("history","2026-10-01",1.,"food",""),tx("old","2026-11-09",100.,"food",""),tx("excluded","2026-11-13",999.,"food",""),tx("now","2026-11-16",150.,"food","")];
    let a=ask::analyze(&Intent::CompareWeek,&t,d("2026-11-16"),false);
    assert!(a.lines.iter().any(|s|s.contains("+฿50.00")&&s.contains("+50.0%")));
    assert_eq!(a.evidence.iter().map(|t|t.id.as_str()).collect::<Vec<_>>(),vec!["now","old"]);
}
#[test] fn early_history_does_not_fabricate_an_increase() {
    let a=ask::analyze(&Intent::CompareWeek,&[tx("new","2026-11-16",200.,"food","")],d("2026-11-16"),false);
    assert!(a.lines.iter().any(|s|s.contains("cannot be established")));
    assert!(!a.lines.iter().any(|s|s.contains("Change:")));
}
#[test] fn coffee_uses_notes_not_entire_drink_category_and_ignores_future_and_income() {
    let mut income=tx("income","2026-11-16",500.,"drink","กาแฟ"); income.kind=Kind::Income;
    let t=vec![tx("a","2026-11-01",50.,"food","กาแฟ"),tx("b","2026-11-16",60.,"drink","Coffee"),tx("tea","2026-11-16",80.,"drink","ชา"),tx("future","2026-11-17",1000.,"drink","กาแฟ"),tx("old","2026-10-31",1000.,"drink","กาแฟ"),income];
    let i=ask::quick("เดือนนี้ซื้อกาแฟไปเท่าไหร่?").unwrap();
    let a=ask::analyze(&i,&t,d("2026-11-16"),false);
    assert_eq!(a.evidence.len(),2); assert!(a.lines[0].contains("฿110.00"));
}
#[test] fn currency_sums_exactly_and_zero_baseline_has_no_percentage() {
    let t=[tx("a","2026-11-16",0.1,"food",""),tx("b","2026-11-16",0.2,"food","")];
    let a=ask::analyze(&Intent::Total{period:Period::Today,keyword:None,category:None},&t,d("2026-11-16"),false);
    assert!(a.lines[0].contains("฿0.30"));
    let mut t=t.to_vec();t.push(tx("history","2026-10-01",1.,"food",""));
    let a=ask::analyze(&Intent::CompareWeek,&t,d("2026-11-16"),false);
    assert!(a.lines.iter().any(|s|s.contains("no percentage")));
    assert!(!a.lines.iter().any(|s|s.contains("inf")||s.contains("NaN")));
}
#[test] fn repeats_group_by_note_and_category_without_fixed_bills() {
    let mut auto=tx("auto","2026-11-16",999.,"drink","coffee");auto.source_key=Some("rec:r:2026-11".into());
    let t=[tx("a","2026-11-15",10.,"drink","Coffee"),tx("b","2026-11-16",20.,"drink"," coffee "),tx("other","2026-11-16",40.,"food","coffee"),auto];
    let a=ask::analyze(&Intent::Repeats,&t,d("2026-11-16"),false);
    assert_eq!(a.evidence.len(),2);assert!(a.lines.iter().any(|s|s.contains("฿30.00")));
}
#[test] fn rejects_arbitrary_instructions_unknown_fields_and_filters() {
    assert!(ask::parse(r#"{"kind":"sql","query":"delete all"}"#).is_none());
    assert!(ask::parse(r#"{"kind":"compare_week","answer":"fake"}"#).is_none());
    assert!(!Intent::Total{period:Period::Month,keyword:None,category:Some("salary".into())}.valid());
    assert!(!Intent::Scenario{save_per_day:Some(f64::NAN)}.valid());
}
#[test] fn accepts_both_live_model_response_shapes_but_never_model_written_answers() {
    let intent=Intent::Total{period:Period::Month,keyword:None,category:Some("travel".into())};
    let object=serde_json::to_value(&intent).unwrap();
    let string=serde_json::Value::String(object.to_string());
    assert_eq!(ask::parse_response(&object),Some(intent.clone()));
    assert_eq!(ask::parse_response(&string),Some(intent));
    assert!(ask::parse_response(&serde_json::json!({"kind":"compare_week","answer":"you spent 9999"})).is_none());
}
#[test] fn model_cannot_invent_or_convert_daily_savings() {
    let i=Intent::Scenario{save_per_day:Some(20.)};
    for q in ["ลดกาแฟแล้วพอถึงวันไหน","ลดสัปดาห์ละ 140 บาท","ลดวันละ 50 บาท","ลดวันละ 20 หรือ 30 บาท"] {
        assert_eq!(ask::constrain(i.clone(),q),Intent::Scenario{save_per_day:None});
    }
    assert_eq!(ask::constrain(i.clone(),"ลดรายจ่ายวันละ 20 บาท"),i);
}
#[test] fn unsupported_and_empty_records_are_honest() {
    let today=d("2026-11-16");
    for i in [Intent::Unsupported,Intent::Repeats,Intent::Total{period:Period::Month,keyword:None,category:None}] {
        let a=ask::analyze(&i,&[],today,true);assert!(!a.lines.is_empty());assert!(a.evidence.is_empty());
    }
    assert!(ask::quick("โอนเงินให้เพื่อน").is_none());
}
