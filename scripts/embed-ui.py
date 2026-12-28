import base64, pathlib, re
root=pathlib.Path.home()/"workspace/nocturne"
app=root/"app"
js=next(app.glob("nocturne-ui-*.js")); wasm=next(app.glob("nocturne-ui-*_bg.wasm")); css=next(app.glob("style-*.css"))
print("assets",js.name,wasm.name,css.name)
# rust-index.html from trunk index: /rust/ prefix, strip integrity
html=(app/"index.html").read_text()
html=re.sub(r'\s+integrity="[^"]*"','',html)
for f in (js,wasm,css):
    html=html.replace(f"/{f.name}",f"/rust/{f.name}")
(root/"rust-index.html").write_text(html)
# relay constants
p=root/"crates/nocturne-relay/src/main.rs"; s=p.read_text()
def b64(f): return base64.b64encode(f.read_bytes()).decode()
jh=js.name.removeprefix("nocturne-ui-").removesuffix(".js")
ch=css.name.removeprefix("style-").removesuffix(".css")
s=re.sub(r'const RUST_NOCTURNE_UI_[0-9A-F]+_JS_B64: &str = "[^"]*";',
         f'const RUST_NOCTURNE_UI_{jh.upper()}_JS_B64: &str = "{b64(js)}";',s,count=1)
s=re.sub(r'const RUST_NOCTURNE_UI_[0-9A-F]+_BG_WASM_B64: &str = "[^"]*";',
         f'const RUST_NOCTURNE_UI_{jh.upper()}_BG_WASM_B64: &str = "{b64(wasm)}";',s,count=1)
s=re.sub(r'const RUST_STYLE_[0-9A-F]+_CSS_B64: &str = "[^"]*";',
         f'const RUST_STYLE_{ch.upper()}_CSS_B64: &str = "{b64(css)}";',s,count=1)
s=re.sub(r'"nocturne-ui-[0-9a-f]+\.js" => \("text/javascript", RUST_NOCTURNE_UI_[0-9A-F]+_JS_B64\)',
         f'"{js.name}" => ("text/javascript", RUST_NOCTURNE_UI_{jh.upper()}_JS_B64)',s,count=1)
s=re.sub(r'"nocturne-ui-[0-9a-f]+_bg\.wasm" => \("application/wasm", RUST_NOCTURNE_UI_[0-9A-F]+_BG_WASM_B64\)',
         f'"{wasm.name}" => ("application/wasm", RUST_NOCTURNE_UI_{jh.upper()}_BG_WASM_B64)',s,count=1)
s=re.sub(r'"style-[0-9a-f]+\.css" => \("text/css", RUST_STYLE_[0-9A-F]+_CSS_B64\)',
         f'"{css.name}" => ("text/css", RUST_STYLE_{ch.upper()}_CSS_B64)',s,count=1)
assert jh in s and ch in s
p.write_text(s)
print("embedded")
