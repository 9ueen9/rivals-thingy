use rms_core::json::*;
#[test]
fn parses_and_writes() {
    let v = parse(r#" {"a": [1, -2, 3.5, 1e3, true, false, null, "x\n\"\\é😀"], "b": {"c": {}}, "a": 7, "big": 9007199254740993} "#).unwrap();
    assert_eq!(v.get("a").unwrap().int(), Some(7), "last duplicate key wins");
    assert_eq!(v.get("big").unwrap().int(), Some(9007199254740993));
    assert_eq!(v.get("b").unwrap().get("c").unwrap().obj().len(), 0);
    let w = parse(r#"{"a":[1,-2,3.5,1000.0,true,false,null,"x\n\"\\é😀"]}"#).unwrap(); let a = w.get("a").unwrap();
    assert_eq!(a.at(0).unwrap().int(), Some(1)); assert_eq!(a.at(2), Some(&V::Num(3.5))); assert_eq!(a.at(3).unwrap().int(), Some(1000));
    assert_eq!(a.at(7).unwrap().str(), Some("x\n\"\\é😀"));
    assert_eq!(parse(&w.dump()).unwrap(), w, "write then read gives the same value");
    assert_eq!(V::obj_of(vec![("k", V::s("a\u{1}b")), ("n", V::Int(3))]).dump(), "{\"k\":\"a\\u0001b\",\"n\":3}");
    for bad in ["", "{", "[1,]", "{\"a\" 1}", "tru", "\"abc", "[1] x", "{1:2}"] { assert!(parse(bad).is_err(), "{bad:?}"); }
    assert!(!V::Int(0).truthy() && !V::s("").truthy() && V::s("a").truthy() && !V::Arr(vec![]).truthy());
}
