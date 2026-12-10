use std::io::Write;
use std::process::{Command, Stdio};

fn find_js_runtime() -> Option<&'static str> {
    ["node", "bun"].into_iter().find(|&bin| {
        Command::new(bin)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

#[test]
fn style_update_with_var_shorthand_is_not_reverted() {
    let Some(runtime) = find_js_runtime() else {
        return;
    };

    let script = r#"
const fs = require("fs");
const vm = require("vm");

const setAttrJs = fs.readFileSync(0, "utf8");
const runnable = setAttrJs.replace(/export\s*\{[^}]*\}\s*;?/g, "");

const ctx = { Set };
vm.runInNewContext(
  runnable + "\nglobalThis.__test = { setAttributeInner };",
  ctx
);

// Minimal CSSStyleDeclaration model implementing css-variables-1 §3.2:
// when a shorthand like `background` contains `var(...)`, its longhands are
// enumerated in `style[i]` but `getPropertyValue(prop)` returns `""`.
function makeElement() {
  let entries = [];
  let setPropertyCalls = [];

  const styleTarget = {
    get length() {
      return entries.length;
    },
    getPropertyValue(prop) {
      const found = entries.find(([k]) => k === prop);
      return found ? found[1] : "";
    },
    setProperty(prop, val) {
      setPropertyCalls.push([prop, val]);
      if (val === "") {
        entries = entries.filter(([k]) => k !== prop);
        return;
      }
      const found = entries.find(([k]) => k === prop);
      if (found) found[1] = val;
      else entries.push([prop, val]);
    },
  };

  const style = new Proxy(styleTarget, {
    get(target, key) {
      if (typeof key === "string" && /^\d+$/.test(key)) {
        const idx = Number(key);
        return entries[idx] ? entries[idx][0] : undefined;
      }
      return target[key];
    },
  });

  function parseStyleAttr(cssText) {
    entries = [];
    for (const decl of cssText.split(";")) {
      const trimmed = decl.trim();
      if (!trimmed) continue;
      const colon = trimmed.indexOf(":");
      if (colon === -1) continue;
      const prop = trimmed.slice(0, colon).trim();
      const val = trimmed.slice(colon + 1).trim();
      if (prop === "background") {
        if (val.includes("var(")) {
          // Pending-substitution longhands: present in style, value is ""
          entries.push(["background-color", ""]);
          entries.push(["background-image", ""]);
        } else {
          entries.push(["background-color", val]);
          entries.push(["background-image", "initial"]);
        }
      } else {
        entries.push([prop, val]);
      }
    }
  }

  return {
    style,
    setAttribute(name, value) {
      if (name === "style") parseStyleAttr(value);
    },
    getSetPropertyCalls() {
      return setPropertyCalls;
    },
    clearCalls() {
      setPropertyCalls = [];
    },
  };
}

// 1. Updating `background: transparent` -> `background: var(--accent)` must not
// restore old `background-*` longhands, while preserving unrelated styles.
const el = makeElement();
ctx.__test.setAttributeInner(el, "color", "blue", "style");
ctx.__test.setAttributeInner(el, "style", "width:20px;background:transparent", "");
el.clearCalls();
ctx.__test.setAttributeInner(el, "style", "width:20px;background:var(--accent)", "");

const calls = el.getSetPropertyCalls();
for (const [prop, val] of calls) {
  if (prop.startsWith("background-")) {
    throw new Error(`Unexpected restore of ${prop}=${val} over var() shorthand`);
  }
}
if (el.style.getPropertyValue("color") !== "blue") {
  throw new Error(`Expected unrelated style color=blue to be preserved, got ${el.style.getPropertyValue("color")}`);
}

// 2. Updating from `background: var(--accent)` to `width: 30px` must not call
// `setProperty("background-color", "")` for empty pending-substitution values.
el.clearCalls();
ctx.__test.setAttributeInner(el, "style", "width:30px", "");
for (const [prop, val] of el.getSetPropertyCalls()) {
  if (val === "") {
    throw new Error(`Unexpected empty setProperty call for ${prop}`);
  }
}
"#;

    let mut child = Command::new(runtime)
        .args(["-e", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn JS runtime");

    child
        .stdin
        .take()
        .unwrap()
        .write_all(include_bytes!("../src/js/set_attribute.js"))
        .expect("failed to write set_attribute.js to stdin");

    let output = child
        .wait_with_output()
        .expect("failed to wait on JS runtime");
    assert!(
        output.status.success(),
        "JS test failed using {runtime}:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
