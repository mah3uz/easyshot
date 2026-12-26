use super::each::cases;
use es_geom::PVec;
use es_model::studio::*;
use es_model::*;
use es_studio::ops::*;
use serde_json::{Value, json};

fn validator() -> jsonschema::Validator {
    jsonschema::validator_for(Batch::json_schema().as_value()).expect("a schema")
}

#[test]
fn every_op_reads_back_as_written_and_matches_the_schema() {
    let schema = validator();
    for case in cases() {
        let given = json!({"ops": [case.right], "base_rev": 3, "client_id": "a", "label": "b"});
        assert!(schema.is_valid(&given), "{given}");
        let batch = Batch::from_value(given).unwrap();
        let written = serde_json::to_value(&batch).unwrap();
        assert!(schema.is_valid(&written), "{written}");
        assert_eq!(Batch::from_json(&written.to_string()).unwrap(), batch);
        for (field, value) in case.right.as_object().unwrap() {
            let kept = &written["ops"][0][field];
            assert!(holds(kept, value), "{field}: {value} became {kept}");
        }
    }
}

/// `written` may add what was left out, such as the default look of a new shape.
fn holds(written: &Value, given: &Value) -> bool {
    match (written, given) {
        (Value::Object(w), Value::Object(g)) => g.iter().all(|(k, v)| holds(&w[k], v)),
        (Value::Array(w), Value::Array(g)) => {
            w.len() == g.len() && w.iter().zip(g).all(|(w, g)| holds(w, g))
        }
        (Value::Number(w), Value::Number(g)) => w.as_f64() == g.as_f64(),
        _ => written == given,
    }
}

#[test]
fn an_unknown_op_or_field_is_refused_by_the_reader_and_the_schema() {
    let schema = validator();
    let refused = |batch: Value| {
        assert!(!schema.is_valid(&batch), "{batch}");
        Batch::from_value(batch).unwrap_err().to_string()
    };
    for case in cases() {
        let mut op = case.right;
        op["surprise"] = true.into();
        let error = refused(json!({ "ops": [op] }));
        assert!(
            error.starts_with("ops[0].surprise: unknown field"),
            "{error}"
        );
    }
    let range = json!({"source": "src_1", "start": 0, "end": 1, "stop": 2});
    let error = refused(json!({"ops": [{"op": "cut", "range": range}]}));
    assert!(
        error.starts_with("ops[0].range.stop: unknown field"),
        "{error}"
    );
    let error = refused(json!({"ops": [{"op": "explode"}]}));
    assert!(error.starts_with("ops[0].op: \"explode\" is not an op; use one of trim, cut"));
    assert_eq!(
        refused(json!({"ops": [{"id": "clip_1"}]})),
        "ops[0].op: is missing; use the name of an op"
    );
    let error = refused(json!({"ops": [], "force": true}));
    assert!(error.starts_with("force: unknown field"), "{error}");
    let error = Batch::from_json("{\"ops\": [").unwrap_err().to_string();
    assert!(error.starts_with("this is not JSON: "), "{error}");
}

#[test]
fn null_is_refused_where_it_would_do_nothing_and_clears_where_it_can() {
    let schema = validator();
    for op in [
        json!({"op": "style_set", "background": null}),
        json!({"op": "zoom_set", "id": "zoom_1", "scale": null}),
        json!({"op": "cut", "range": null}),
    ] {
        let batch = json!({ "ops": [op] });
        assert!(!schema.is_valid(&batch), "{batch}");
        assert!(Batch::from_value(batch).is_err());
    }
    for op in [
        json!({"op": "watermark_set", "image": null}),
        json!({"op": "caption_style", "spoken_word_color": null}),
        json!({"op": "crop_set", "rect": null}),
        json!({"op": "range_set", "range": null}),
    ] {
        let batch = json!({ "ops": [op] });
        assert!(schema.is_valid(&batch), "{batch}");
        let read = Batch::from_value(batch.clone()).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), batch);
    }
    assert!(Batch::from_value(json!({"ops": [{"op": "crop_set"}]})).is_err());
}

#[test]
fn every_kind_of_shape_survives_json() {
    let points = vec![
        PVec::new(1.0, 2.0),
        PVec {
            x: 3.0,
            y: 4.0,
            z: 0.8,
        },
    ];
    let kinds = [
        ShapeKind::Geo(GeoProps {
            fill: FillStyle::Solid,
            ..GeoProps::default()
        }),
        ShapeKind::Draw(DrawProps {
            points: points.clone(),
            ..DrawProps::default()
        }),
        ShapeKind::Arrow(ArrowProps {
            bend: 9.0,
            ..ArrowProps::default()
        }),
        ShapeKind::Text(TextProps {
            swatch: Swatch::custom(1, 2, 3, 4),
            fill: Some(Swatch::white()),
            border: Some(TextBorder::default()),
            ..TextProps::default()
        }),
        ShapeKind::Redaction(RedactionProps::default()),
        ShapeKind::Highlight(HighlightProps::default()),
        ShapeKind::Highlighter(HighlighterProps {
            points,
            ..HighlighterProps::default()
        }),
        ShapeKind::Numbered(NumberedProps::default()),
    ];
    let span = SourceSpan {
        source: "src_1".parse().unwrap(),
        start: Ticks(0),
        end: Ticks(90),
    };
    let schema = validator();
    for kind in kinds {
        let mut shape = AnnoShape::new(1.5, 2.5, kind);
        shape.rotation = 0.25;
        shape.mirrored = true;
        let op = AnnotationAdd {
            range: span.into(),
            shape,
            fade_in: None,
            fade_out: Some(Ticks::from_millis(125)),
            r#as: Some("a".into()),
        };
        let batch = Batch::new([op.into()]);
        let written = serde_json::to_value(&batch).unwrap();
        assert!(schema.is_valid(&written), "{written}");
        assert_eq!(Batch::from_value(written).unwrap(), batch);
    }
}

#[test]
fn a_time_or_a_colour_that_is_none_is_refused() {
    let error = |op: Value| {
        Batch::from_value(json!({ "ops": [op] }))
            .unwrap_err()
            .to_string()
    };
    assert_eq!(
        error(json!({"op": "split", "output_at": 1e12})),
        "ops[0].output_at: 1000000000000 is too far away; use seconds, up to 3600000"
    );
    for bad in [
        "ff0000", "#ff000", "#ff00000", "#+f0000", "#ff00é", "red", "",
    ] {
        let message = error(json!({"op": "style_set", "background": {"solid": bad}}));
        assert!(
            message.starts_with("ops[0].background.solid: "),
            "{message}"
        );
    }
}
