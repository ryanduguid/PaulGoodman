# Mutation score (argument parsing)

Measured locally on 2026-12-13 UTC at [f407ef525088992e70db776313cac83c5ece8f11](https://github.com/ryanduguid/PaulGoodman/commit/f407ef525088992e70db776313cac83c5ece8f11) · [src/argparse.rs](https://github.com/ryanduguid/PaulGoodman/blob/f407ef525088992e70db776313cac83c5ece8f11/src/argparse.rs).

**76.2%** from 241 caught, 60 missed and 15 timed out. Excluded for compilation errors in the mutated source · 29.

Selected tests passed in both the clean run and the baseline · 14.

| Mutation | Outcome |
| --- | --- |
| `src/argparse.rs:63:9: replace Action::positional -> Self with Default::default()` | Unviable |
| `src/argparse.rs:77:9: replace Action::option -> Self with Default::default()` | Unviable |
| `src/argparse.rs:92:9: replace Action::flag -> Self with Default::default()` | Unviable |
| `src/argparse.rs:93:13: delete field kind from struct Self expression in Action::flag` | CaughtMutant |
| `src/argparse.rs:94:13: delete field nargs from struct Self expression in Action::flag` | CaughtMutant |
| `src/argparse.rs:95:13: delete field default from struct Self expression in Action::flag` | MissedMutant |
| `src/argparse.rs:100:9: replace Action::append -> Self with Default::default()` | Unviable |
| `src/argparse.rs:101:13: delete field kind from struct Self expression in Action::append` | CaughtMutant |
| `src/argparse.rs:102:13: delete field default from struct Self expression in Action::append` | MissedMutant |
| `src/argparse.rs:107:9: replace Action::default -> Self with Default::default()` | Unviable |
| `src/argparse.rs:111:9: replace Action::required -> Self with Default::default()` | Unviable |
| `src/argparse.rs:115:9: replace Action::int -> Self with Default::default()` | Unviable |
| `src/argparse.rs:119:9: replace Action::help -> Self with Default::default()` | Unviable |
| `src/argparse.rs:124:9: replace Action::one_or_more -> Self with Default::default()` | Unviable |
| `src/argparse.rs:128:9: replace Action::metavar -> Self with Default::default()` | Unviable |
| `src/argparse.rs:132:9: replace Action::choices -> Self with Default::default()` | Unviable |
| `src/argparse.rs:136:9: replace Action::help_action -> Self with Default::default()` | Unviable |
| `src/argparse.rs:161:9: replace Parser::description -> Self with Default::default()` | Unviable |
| `src/argparse.rs:165:9: replace Parser::arg -> Self with Default::default()` | Unviable |
| `src/argparse.rs:170:9: replace Parser::subcommands -> Self with Default::default()` | Unviable |
| `src/argparse.rs:191:9: replace Parser::sub -> Self with Default::default()` | Unviable |
| `src/argparse.rs:193:13: replace && with \|\| in Parser::sub` | Unviable |
| `src/argparse.rs:192:71: replace == with != in Parser::sub` | CaughtMutant |
| `src/argparse.rs:217:9: replace Exit::report -> i32 with 0` | CaughtMutant |
| `src/argparse.rs:217:9: replace Exit::report -> i32 with 1` | CaughtMutant |
| `src/argparse.rs:217:9: replace Exit::report -> i32 with -1` | CaughtMutant |
| `src/argparse.rs:235:5: replace width -> usize with 0` | CaughtMutant |
| `src/argparse.rs:235:5: replace width -> usize with 1` | CaughtMutant |
| `src/argparse.rs:235:48: replace - with + in width` | CaughtMutant |
| `src/argparse.rs:235:48: replace - with / in width` | CaughtMutant |
| `src/argparse.rs:246:5: replace part -> Part with Default::default()` | Unviable |
| `src/argparse.rs:250:5: replace is_long -> bool with true` | MissedMutant |
| `src/argparse.rs:250:5: replace is_long -> bool with false` | MissedMutant |
| `src/argparse.rs:250:28: replace > with == in is_long` | MissedMutant |
| `src/argparse.rs:250:28: replace > with < in is_long` | MissedMutant |
| `src/argparse.rs:250:28: replace > with >= in is_long` | MissedMutant |
| `src/argparse.rs:254:5: replace metavar -> String with String::new()` | CaughtMutant |
| `src/argparse.rs:254:5: replace metavar -> String with "xyzzy".into()` | CaughtMutant |
| `src/argparse.rs:264:5: replace format_args -> String with String::new()` | CaughtMutant |
| `src/argparse.rs:264:5: replace format_args -> String with "xyzzy".into()` | CaughtMutant |
| `src/argparse.rs:274:5: replace usage_parts -> (Vec<Part>, Vec<Part>) with (vec![], vec![])` | CaughtMutant |
| `src/argparse.rs:274:5: replace usage_parts -> (Vec<Part>, Vec<Part>) with (vec![], vec![Default::default()])` | Unviable |
| `src/argparse.rs:274:5: replace usage_parts -> (Vec<Part>, Vec<Part>) with (vec![Default::default()], vec![])` | Unviable |
| `src/argparse.rs:274:5: replace usage_parts -> (Vec<Part>, Vec<Part>) with (vec![Default::default()], vec![Default::default()])` | Unviable |
| `src/argparse.rs:291:49: replace == with != in usage_parts` | CaughtMutant |
| `src/argparse.rs:311:5: replace format_usage -> String with String::new()` | CaughtMutant |
| `src/argparse.rs:311:5: replace format_usage -> String with "xyzzy".into()` | CaughtMutant |
| `src/argparse.rs:323:63: replace <= with > in format_usage` | CaughtMutant |
| `src/argparse.rs:323:32: replace + with - in format_usage` | CaughtMutant |
| `src/argparse.rs:323:32: replace + with * in format_usage` | CaughtMutant |
| `src/argparse.rs:342:5: replace wrapped_usage -> String with String::new()` | CaughtMutant |
| `src/argparse.rs:342:5: replace wrapped_usage -> String with "xyzzy".into()` | CaughtMutant |
| `src/argparse.rs:347:51: replace <= with > in wrapped_usage` | CaughtMutant |
| `src/argparse.rs:347:20: replace + with - in wrapped_usage` | CaughtMutant |
| `src/argparse.rs:347:20: replace + with * in wrapped_usage` | MissedMutant |
| `src/argparse.rs:347:59: replace * with + in wrapped_usage` | CaughtMutant |
| `src/argparse.rs:347:59: replace * with / in wrapped_usage` | CaughtMutant |
| `src/argparse.rs:348:67: replace + with - in wrapped_usage` | CaughtMutant |
| `src/argparse.rs:348:67: replace + with * in wrapped_usage` | CaughtMutant |
| `src/argparse.rs:348:44: replace + with - in wrapped_usage` | CaughtMutant |
| `src/argparse.rs:348:44: replace + with * in wrapped_usage` | CaughtMutant |
| `src/argparse.rs:361:20: replace > with == in wrapped_usage` | CaughtMutant |
| `src/argparse.rs:361:20: replace > with < in wrapped_usage` | CaughtMutant |
| `src/argparse.rs:361:20: replace > with >= in wrapped_usage` | CaughtMutant |
| `src/argparse.rs:374:5: replace usage_lines -> Vec<String> with vec![]` | CaughtMutant |
| `src/argparse.rs:374:5: replace usage_lines -> Vec<String> with vec![String::new()]` | CaughtMutant |
| `src/argparse.rs:374:5: replace usage_lines -> Vec<String> with vec!["xyzzy".into()]` | CaughtMutant |
| `src/argparse.rs:377:60: replace - with + in usage_lines` | MissedMutant |
| `src/argparse.rs:377:60: replace - with / in usage_lines` | MissedMutant |
| `src/argparse.rs:380:49: replace && with \|\| in usage_lines` | CaughtMutant |
| `src/argparse.rs:380:36: replace > with == in usage_lines` | CaughtMutant |
| `src/argparse.rs:380:36: replace > with < in usage_lines` | CaughtMutant |
| `src/argparse.rs:380:36: replace > with >= in usage_lines` | CaughtMutant |
| `src/argparse.rs:380:25: replace + with - in usage_lines` | CaughtMutant |
| `src/argparse.rs:380:25: replace + with * in usage_lines` | MissedMutant |
| `src/argparse.rs:380:21: replace + with - in usage_lines` | CaughtMutant |
| `src/argparse.rs:380:21: replace + with * in usage_lines` | MissedMutant |
| `src/argparse.rs:380:52: delete ! in usage_lines` | CaughtMutant |
| `src/argparse.rs:383:38: replace - with + in usage_lines` | CaughtMutant |
| `src/argparse.rs:383:38: replace - with / in usage_lines` | CaughtMutant |
| `src/argparse.rs:386:18: replace += with -= in usage_lines` | CaughtMutant |
| `src/argparse.rs:386:18: replace += with *= in usage_lines` | CaughtMutant |
| `src/argparse.rs:386:30: replace + with - in usage_lines` | CaughtMutant |
| `src/argparse.rs:386:30: replace + with * in usage_lines` | CaughtMutant |
| `src/argparse.rs:388:8: delete ! in usage_lines` | CaughtMutant |
| `src/argparse.rs:391:29: replace && with \|\| in usage_lines` | CaughtMutant |
| `src/argparse.rs:391:32: delete ! in usage_lines` | CaughtMutant |
| `src/argparse.rs:398:5: replace invocation -> Part with Default::default()` | Unviable |
| `src/argparse.rs:416:21: replace == with != in invocation` | CaughtMutant |
| `src/argparse.rs:430:5: replace rows_for -> Vec<Row> with vec![]` | CaughtMutant |
| `src/argparse.rs:430:5: replace rows_for -> Vec<Row> with vec![Default::default()]` | Unviable |
| `src/argparse.rs:434:49: replace == with != in rows_for` | CaughtMutant |
| `src/argparse.rs:437:24: replace == with != in rows_for` | CaughtMutant |
| `src/argparse.rs:453:5: replace normalise -> String with String::new()` | CaughtMutant |
| `src/argparse.rs:453:5: replace normalise -> String with "xyzzy".into()` | CaughtMutant |
| `src/argparse.rs:454:21: delete ! in normalise` | CaughtMutant |
| `src/argparse.rs:460:5: replace format_rows -> String with String::new()` | CaughtMutant |
| `src/argparse.rs:460:5: replace format_rows -> String with "xyzzy".into()` | CaughtMutant |
| `src/argparse.rs:462:37: replace + with - in format_rows` | CaughtMutant |
| `src/argparse.rs:462:37: replace + with * in format_rows` | CaughtMutant |
| `src/argparse.rs:466:64: replace + with - in format_rows` | CaughtMutant |
| `src/argparse.rs:466:64: replace + with * in format_rows` | CaughtMutant |
| `src/argparse.rs:468:47: delete ! in format_rows` | CaughtMutant |
| `src/argparse.rs:477:61: replace <= with > in format_rows` | CaughtMutant |
| `src/argparse.rs:503:5: replace format_help -> String with String::new()` | CaughtMutant |
| `src/argparse.rs:503:5: replace format_help -> String with "xyzzy".into()` | CaughtMutant |
| `src/argparse.rs:513:43: replace + with - in format_help` | CaughtMutant |
| `src/argparse.rs:513:43: replace + with * in format_help` | CaughtMutant |
| `src/argparse.rs:539:9: replace Parser::error -> Exit with Default::default()` | Unviable |
| `src/argparse.rs:544:5: replace error_text -> String with String::new()` | CaughtMutant |
| `src/argparse.rs:544:5: replace error_text -> String with "xyzzy".into()` | CaughtMutant |
| `src/argparse.rs:559:9: replace ArgError::render -> String with String::new()` | CaughtMutant |
| `src/argparse.rs:559:9: replace ArgError::render -> String with "xyzzy".into()` | CaughtMutant |
| `src/argparse.rs:567:5: replace action_name -> String with String::new()` | CaughtMutant |
| `src/argparse.rs:567:5: replace action_name -> String with "xyzzy".into()` | CaughtMutant |
| `src/argparse.rs:567:8: delete ! in action_name` | CaughtMutant |
| `src/argparse.rs:583:9: replace <impl From<ArgError> for Fail>::from -> Self with Default::default()` | Unviable |
| `src/argparse.rs:593:5: replace looks_like_negative_number -> bool with true` | MissedMutant |
| `src/argparse.rs:593:5: replace looks_like_negative_number -> bool with false` | CaughtMutant |
| `src/argparse.rs:596:9: replace \|\| with && in looks_like_negative_number` | CaughtMutant |
| `src/argparse.rs:595:23: replace && with \|\| in looks_like_negative_number` | MissedMutant |
| `src/argparse.rs:595:6: delete ! in looks_like_negative_number` | MissedMutant |
| `src/argparse.rs:597:56: replace && with \|\| in looks_like_negative_number` | MissedMutant |
| `src/argparse.rs:597:36: replace && with \|\| in looks_like_negative_number` | MissedMutant |
| `src/argparse.rs:597:39: delete ! in looks_like_negative_number` | CaughtMutant |
| `src/argparse.rs:603:9: replace Parser::option_map -> Vec<(String, usize)> with vec![]` | CaughtMutant |
| `src/argparse.rs:603:9: replace Parser::option_map -> Vec<(String, usize)> with vec![(String::new(), 0)]` | CaughtMutant |
| `src/argparse.rs:603:9: replace Parser::option_map -> Vec<(String, usize)> with vec![(String::new(), 1)]` | CaughtMutant |
| `src/argparse.rs:603:9: replace Parser::option_map -> Vec<(String, usize)> with vec![("xyzzy".into(), 0)]` | CaughtMutant |
| `src/argparse.rs:603:9: replace Parser::option_map -> Vec<(String, usize)> with vec![("xyzzy".into(), 1)]` | CaughtMutant |
| `src/argparse.rs:613:9: replace Parser::parse_optional -> Option<Vec<OptionTuple>> with None` | CaughtMutant |
| `src/argparse.rs:613:9: replace Parser::parse_optional -> Option<Vec<OptionTuple>> with Some(vec![])` | CaughtMutant |
| `src/argparse.rs:613:9: replace Parser::parse_optional -> Option<Vec<OptionTuple>> with Some(vec![Default::default()])` | CaughtMutant |
| `src/argparse.rs:613:27: replace \|\| with && in Parser::parse_optional` | CaughtMutant |
| `src/argparse.rs:613:30: delete ! in Parser::parse_optional` | CaughtMutant |
| `src/argparse.rs:617:58: replace == with != in Parser::parse_optional` | CaughtMutant |
| `src/argparse.rs:620:32: replace == with != in Parser::parse_optional` | CaughtMutant |
| `src/argparse.rs:624:13: replace && with \|\| in Parser::parse_optional` | Unviable |
| `src/argparse.rs:624:62: replace == with != in Parser::parse_optional` | CaughtMutant |
| `src/argparse.rs:634:12: delete ! in Parser::parse_optional` | CaughtMutant |
| `src/argparse.rs:647:9: replace Parser::option_tuples -> Vec<OptionTuple> with vec![]` | CaughtMutant |
| `src/argparse.rs:647:9: replace Parser::option_tuples -> Vec<OptionTuple> with vec![Default::default()]` | CaughtMutant |
| `src/argparse.rs:653:19: replace == with != in Parser::option_tuples` | CaughtMutant |
| `src/argparse.rs:663:23: replace == with != in Parser::option_tuples` | CaughtMutant |
| `src/argparse.rs:679:9: replace Parser::nargs_pattern -> &'static str with ""` | CaughtMutant |
| `src/argparse.rs:679:9: replace Parser::nargs_pattern -> &'static str with "xyzzy"` | CaughtMutant |
| `src/argparse.rs:679:22: delete ! in Parser::nargs_pattern` | CaughtMutant |
| `src/argparse.rs:693:9: replace Parser::match_argument -> Result<usize, ArgError> with Ok(0)` | CaughtMutant |
| `src/argparse.rs:693:9: replace Parser::match_argument -> Result<usize, ArgError> with Ok(1)` | CaughtMutant |
| `src/argparse.rs:699:21: delete match arm Nargs::OneOrMore in Parser::match_argument` | CaughtMutant |
| `src/argparse.rs:707:9: replace Parser::match_partial -> Vec<usize> with vec![]` | CaughtMutant |
| `src/argparse.rs:707:9: replace Parser::match_partial -> Vec<usize> with vec![0]` | CaughtMutant |
| `src/argparse.rs:707:9: replace Parser::match_partial -> Vec<usize> with vec![1]` | CaughtMutant |
| `src/argparse.rs:725:9: replace Parser::convert -> Result<Value, ArgError> with Ok(Default::default())` | Unviable |
| `src/argparse.rs:738:9: replace Parser::check -> Result<(), ArgError> with Ok(())` | CaughtMutant |
| `src/argparse.rs:741:37: replace == with != in Parser::check` | CaughtMutant |
| `src/argparse.rs:772:9: replace Parser::values -> Result<Value, ArgError> with Ok(Default::default())` | Unviable |
| `src/argparse.rs:772:28: replace && with \|\| in Parser::values` | MissedMutant |
| `src/argparse.rs:772:23: replace == with != in Parser::values` | CaughtMutant |
| `src/argparse.rs:772:44: replace == with != in Parser::values` | CaughtMutant |
| `src/argparse.rs:775:17: delete match arm Value::Int(n) in Parser::values` | MissedMutant |
| `src/argparse.rs:780:25: replace == with != in Parser::values` | CaughtMutant |
| `src/argparse.rs:788:25: replace == with != in Parser::values` | CaughtMutant |
| `src/argparse.rs:803:9: replace Parser::take -> Result<(), Fail> with Ok(())` | CaughtMutant |
| `src/argparse.rs:821:21: delete match arm Some(Value::List(items)) in Parser::take` | CaughtMutant |
| `src/argparse.rs:827:21: delete match arm Value::Int(n) in Parser::take` | CaughtMutant |
| `src/argparse.rs:838:48: replace == with != in Parser::take` | CaughtMutant |
| `src/argparse.rs:850:9: replace Parser::parse_known -> Result<(Namespace, Vec<String>), Exit> with Ok((Default::default(), vec![]))` | CaughtMutant |
| `src/argparse.rs:850:9: replace Parser::parse_known -> Result<(Namespace, Vec<String>), Exit> with Ok((Default::default(), vec![String::new()]))` | CaughtMutant |
| `src/argparse.rs:850:9: replace Parser::parse_known -> Result<(Namespace, Vec<String>), Exit> with Ok((Default::default(), vec!["xyzzy".into()]))` | CaughtMutant |
| `src/argparse.rs:857:9: replace Parser::parse_inner -> Result<(Namespace, Vec<String>), Fail> with Ok((Default::default(), vec![]))` | CaughtMutant |
| `src/argparse.rs:857:9: replace Parser::parse_inner -> Result<(Namespace, Vec<String>), Fail> with Ok((Default::default(), vec![String::new()]))` | CaughtMutant |
| `src/argparse.rs:857:9: replace Parser::parse_inner -> Result<(Namespace, Vec<String>), Fail> with Ok((Default::default(), vec!["xyzzy".into()]))` | CaughtMutant |
| `src/argparse.rs:859:28: replace != with == in Parser::parse_inner` | MissedMutant |
| `src/argparse.rs:869:27: replace == with != in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:904:70: replace + with - in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:904:70: replace + with * in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:905:33: replace == with != in Parser::parse_inner` | MissedMutant |
| `src/argparse.rs:906:54: replace == with != in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:910:21: replace && with \|\| in Parser::parse_inner` | Unviable |
| `src/argparse.rs:909:48: replace + with - in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:909:48: replace + with * in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:910:67: replace == with != in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:914:23: replace += with -= in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:914:23: replace += with *= in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:921:61: delete - in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:923:30: replace <= with > in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:925:47: replace && with \|\| in Parser::parse_inner` | Timeout |
| `src/argparse.rs:925:33: replace <= with > in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:925:50: delete ! in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:926:22: replace += with -= in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:926:22: replace += with *= in Parser::parse_inner` | Timeout |
| `src/argparse.rs:928:22: replace != with == in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:931:24: replace > with == in Parser::parse_inner` | MissedMutant |
| `src/argparse.rs:931:24: replace > with < in Parser::parse_inner` | MissedMutant |
| `src/argparse.rs:931:24: replace > with >= in Parser::parse_inner` | Timeout |
| `src/argparse.rs:937:16: delete ! in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:957:41: replace && with \|\| in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:957:44: delete ! in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:960:12: delete ! in Parser::parse_inner` | CaughtMutant |
| `src/argparse.rs:983:9: replace Parser::consume_optional -> Result<usize, Fail> with Ok(0)` | Timeout |
| `src/argparse.rs:983:9: replace Parser::consume_optional -> Result<usize, Fail> with Ok(1)` | Timeout |
| `src/argparse.rs:984:25: replace > with == in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:984:25: replace > with < in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:984:25: replace > with >= in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1001:33: replace + with - in Parser::consume_optional` | MissedMutant |
| `src/argparse.rs:1001:33: replace + with * in Parser::consume_optional` | MissedMutant |
| `src/argparse.rs:1007:54: replace && with \|\| in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1007:31: replace && with \|\| in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1007:26: replace == with != in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1007:41: replace != with == in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1007:57: delete ! in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1008:70: replace \|\| with && in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1008:55: delete ! in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1018:69: replace == with != in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1034:42: replace + with - in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1034:42: replace + with * in Parser::consume_optional` | Timeout |
| `src/argparse.rs:1038:33: replace == with != in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1039:34: replace + with - in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1039:34: replace + with * in Parser::consume_optional` | Timeout |
| `src/argparse.rs:1049:35: replace + with - in Parser::consume_optional` | Timeout |
| `src/argparse.rs:1049:35: replace + with * in Parser::consume_optional` | Timeout |
| `src/argparse.rs:1051:30: replace + with - in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1051:30: replace + with * in Parser::consume_optional` | CaughtMutant |
| `src/argparse.rs:1064:9: replace Parser::parse -> Result<Namespace, Exit> with Ok(Default::default())` | CaughtMutant |
| `src/argparse.rs:1065:12: delete ! in Parser::parse` | CaughtMutant |
| `src/argparse.rs:1079:5: replace sequence_ratio -> f64 with 0.0` | CaughtMutant |
| `src/argparse.rs:1079:5: replace sequence_ratio -> f64 with 1.0` | CaughtMutant |
| `src/argparse.rs:1079:5: replace sequence_ratio -> f64 with -1.0` | CaughtMutant |
| `src/argparse.rs:1083:16: replace >= with < in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1084:35: replace + with - in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1084:35: replace + with * in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1084:29: replace / with % in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1084:29: replace / with * in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1085:47: replace <= with > in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1092:14: replace > with == in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1092:14: replace > with < in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1092:14: replace > with >= in sequence_ratio` | Timeout |
| `src/argparse.rs:1093:21: replace += with -= in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1093:21: replace += with *= in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1094:24: replace && with \|\| in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1094:20: replace < with == in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1094:20: replace < with > in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1094:20: replace < with <= in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1094:31: replace < with == in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1094:31: replace < with > in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1094:31: replace < with <= in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1097:28: replace && with \|\| in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1097:22: replace < with == in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1097:22: replace < with > in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1097:22: replace < with <= in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1097:18: replace + with - in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1097:18: replace + with * in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1097:37: replace < with == in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1097:37: replace < with > in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1097:37: replace < with <= in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1097:33: replace + with - in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1097:33: replace + with * in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1098:31: replace + with - in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1098:31: replace + with * in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1098:43: replace + with - in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1098:43: replace + with * in sequence_ratio` | MissedMutant |
| `src/argparse.rs:1104:26: replace / with % in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1104:26: replace / with * in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1104:9: replace * with + in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1104:9: replace * with / in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1104:37: replace + with - in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1104:37: replace + with * in sequence_ratio` | CaughtMutant |
| `src/argparse.rs:1113:5: replace longest_match -> (usize, usize, usize) with (0, 0, 0)` | CaughtMutant |
| `src/argparse.rs:1113:5: replace longest_match -> (usize, usize, usize) with (0, 0, 1)` | Timeout |
| `src/argparse.rs:1113:5: replace longest_match -> (usize, usize, usize) with (0, 1, 0)` | CaughtMutant |
| `src/argparse.rs:1113:5: replace longest_match -> (usize, usize, usize) with (0, 1, 1)` | Timeout |
| `src/argparse.rs:1113:5: replace longest_match -> (usize, usize, usize) with (1, 0, 0)` | CaughtMutant |
| `src/argparse.rs:1113:5: replace longest_match -> (usize, usize, usize) with (1, 0, 1)` | Timeout |
| `src/argparse.rs:1113:5: replace longest_match -> (usize, usize, usize) with (1, 1, 0)` | CaughtMutant |
| `src/argparse.rs:1113:5: replace longest_match -> (usize, usize, usize) with (1, 1, 1)` | Timeout |
| `src/argparse.rs:1118:18: replace < with == in longest_match` | CaughtMutant |
| `src/argparse.rs:1118:18: replace < with > in longest_match` | MissedMutant |
| `src/argparse.rs:1118:18: replace < with <= in longest_match` | MissedMutant |
| `src/argparse.rs:1121:18: replace >= with < in longest_match` | CaughtMutant |
| `src/argparse.rs:1129:17: replace + with - in longest_match` | CaughtMutant |
| `src/argparse.rs:1129:17: replace + with * in longest_match` | CaughtMutant |
| `src/argparse.rs:1131:18: replace > with == in longest_match` | CaughtMutant |
| `src/argparse.rs:1131:18: replace > with < in longest_match` | CaughtMutant |
| `src/argparse.rs:1131:18: replace > with >= in longest_match` | CaughtMutant |
| `src/argparse.rs:1132:51: replace - with + in longest_match` | CaughtMutant |
| `src/argparse.rs:1132:51: replace - with / in longest_match` | MissedMutant |
| `src/argparse.rs:1132:47: replace + with - in longest_match` | CaughtMutant |
| `src/argparse.rs:1132:47: replace + with * in longest_match` | CaughtMutant |
| `src/argparse.rs:1132:62: replace - with + in longest_match` | CaughtMutant |
| `src/argparse.rs:1132:62: replace - with / in longest_match` | MissedMutant |
| `src/argparse.rs:1132:58: replace + with - in longest_match` | CaughtMutant |
| `src/argparse.rs:1132:58: replace + with * in longest_match` | CaughtMutant |
| `src/argparse.rs:1137:38: replace && with \|\| in longest_match` | CaughtMutant |
| `src/argparse.rs:1137:23: replace && with \|\| in longest_match` | CaughtMutant |
| `src/argparse.rs:1137:17: replace > with == in longest_match` | CaughtMutant |
| `src/argparse.rs:1137:17: replace > with < in longest_match` | MissedMutant |
| `src/argparse.rs:1137:17: replace > with >= in longest_match` | CaughtMutant |
| `src/argparse.rs:1137:32: replace > with == in longest_match` | CaughtMutant |
| `src/argparse.rs:1137:32: replace > with < in longest_match` | MissedMutant |
| `src/argparse.rs:1137:32: replace > with >= in longest_match` | CaughtMutant |
| `src/argparse.rs:1137:54: replace == with != in longest_match` | CaughtMutant |
| `src/argparse.rs:1137:49: replace - with + in longest_match` | MissedMutant |
| `src/argparse.rs:1137:49: replace - with / in longest_match` | MissedMutant |
| `src/argparse.rs:1137:65: replace - with + in longest_match` | CaughtMutant |
| `src/argparse.rs:1137:65: replace - with / in longest_match` | MissedMutant |
| `src/argparse.rs:1138:43: replace - with + in longest_match` | MissedMutant |
| `src/argparse.rs:1138:43: replace - with / in longest_match` | CaughtMutant |
| `src/argparse.rs:1138:54: replace - with + in longest_match` | MissedMutant |
| `src/argparse.rs:1138:54: replace - with / in longest_match` | MissedMutant |
| `src/argparse.rs:1138:68: replace + with - in longest_match` | MissedMutant |
| `src/argparse.rs:1138:68: replace + with * in longest_match` | MissedMutant |
| `src/argparse.rs:1142:9: replace && with \|\| in longest_match` | CaughtMutant |
| `src/argparse.rs:1141:9: replace && with \|\| in longest_match` | CaughtMutant |
| `src/argparse.rs:1140:28: replace < with == in longest_match` | CaughtMutant |
| `src/argparse.rs:1140:28: replace < with > in longest_match` | MissedMutant |
| `src/argparse.rs:1140:28: replace < with <= in longest_match` | CaughtMutant |
| `src/argparse.rs:1140:17: replace + with - in longest_match` | CaughtMutant |
| `src/argparse.rs:1140:17: replace + with * in longest_match` | CaughtMutant |
| `src/argparse.rs:1141:29: replace < with == in longest_match` | CaughtMutant |
| `src/argparse.rs:1141:29: replace < with > in longest_match` | MissedMutant |
| `src/argparse.rs:1141:29: replace < with <= in longest_match` | CaughtMutant |
| `src/argparse.rs:1141:18: replace + with - in longest_match` | CaughtMutant |
| `src/argparse.rs:1141:18: replace + with * in longest_match` | CaughtMutant |
| `src/argparse.rs:1142:32: replace == with != in longest_match` | CaughtMutant |
| `src/argparse.rs:1142:20: replace + with - in longest_match` | CaughtMutant |
| `src/argparse.rs:1142:20: replace + with * in longest_match` | CaughtMutant |
| `src/argparse.rs:1142:43: replace + with - in longest_match` | CaughtMutant |
| `src/argparse.rs:1142:43: replace + with * in longest_match` | CaughtMutant |
| `src/argparse.rs:1144:18: replace += with -= in longest_match` | CaughtMutant |
| `src/argparse.rs:1144:18: replace += with *= in longest_match` | Timeout |
| `src/argparse.rs:1151:5: replace close_match -> Option<&'a str> with None` | CaughtMutant |
| `src/argparse.rs:1151:5: replace close_match -> Option<&'a str> with Some("")` | CaughtMutant |
| `src/argparse.rs:1151:5: replace close_match -> Option<&'a str> with Some("xyzzy")` | CaughtMutant |
| `src/argparse.rs:1160:37: replace >= with < in close_match` | CaughtMutant |
| `src/argparse.rs:1174:9: replace <impl Get for Namespace>::str -> Option<String> with None` | CaughtMutant |
| `src/argparse.rs:1174:9: replace <impl Get for Namespace>::str -> Option<String> with Some(String::new())` | CaughtMutant |
| `src/argparse.rs:1174:9: replace <impl Get for Namespace>::str -> Option<String> with Some("xyzzy".into())` | CaughtMutant |
| `src/argparse.rs:1175:13: delete match arm Some(Value::Str(s)) in <impl Get for Namespace>::str` | CaughtMutant |
| `src/argparse.rs:1180:9: replace <impl Get for Namespace>::flag -> bool with true` | CaughtMutant |
| `src/argparse.rs:1180:9: replace <impl Get for Namespace>::flag -> bool with false` | CaughtMutant |
| `src/argparse.rs:1183:9: replace <impl Get for Namespace>::list -> Vec<String> with vec![]` | CaughtMutant |
| `src/argparse.rs:1183:9: replace <impl Get for Namespace>::list -> Vec<String> with vec![String::new()]` | CaughtMutant |
| `src/argparse.rs:1183:9: replace <impl Get for Namespace>::list -> Vec<String> with vec!["xyzzy".into()]` | CaughtMutant |
| `src/argparse.rs:1184:13: delete match arm Some(Value::List(items)) in <impl Get for Namespace>::list` | CaughtMutant |

Rust mutation score v1 uses 100 × caught / (caught + missed + timed out), rounded down to one decimal place. No viable mutants gives N/A. Only the named production file is in scope. No extra exclusions.

## Reproduce the measurement

Use a disposable checkout of the measured commit on Linux x86-64 with Rust 1.100.1 and cargo-mutants 27.1.0. The run used default features and offline dependencies. The command temporarily changes the selected source file. The local run used a 15-second limit per mutation. The manual workflow allows 90 seconds. Both count a timeout as viable and uncaught.

~~~sh
export CARGO_PROFILE_TEST_DEBUG=0 CARGO_TERM_COLOR=never RUST_TEST_THREADS=1 CARGO_PROFILE_TEST_OPT_LEVEL=0
cargo test --locked -p tax-radar-au --test=argparse
cargo mutants --no-config --no-shuffle --package tax-radar-au --file src/argparse.rs --cargo-arg=--locked --cargo-arg=--test=argparse --in-place --timeout 15
~~~

## Updates

This is the last verified result for the scope above. To refresh it, run the manual mutation workflow on the default branch, check the evidence and submit the report and badge together for review. A failed run leaves the last verified result in place.
