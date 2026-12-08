// Renders the master SVG and the small-size SVGs from settings.json using lab.html's generator.
const fs=require('fs');const src=fs.readFileSync(__dirname+'/lab.html','utf8').match(/<script>([\s\S]*)<\/script>/)[1];
const fn=src.slice(src.indexOf('function rng'),src.indexOf('const M=document'));
const S=JSON.parse(fs.readFileSync(__dirname+'/settings.json','utf8'));
const svg=new Function('S',fn+';return svg;')(S);
for(const s of [256,64,32,16])fs.writeFileSync(`${__dirname}/trees-${s}.svg`,svg(s,'i'));
