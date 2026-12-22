// Rigenera icona Windows, icona della finestra e banner a partire da prospicio.svg.
// Uso: npm install --no-save @resvg/resvg-js && node assets/icona.cjs
const fs = require('node:fs');
const path = require('node:path');
const { Resvg } = require('@resvg/resvg-js');
const at = (name) => path.join(__dirname, name);
const svg = fs.readFileSync(at('prospicio.svg'), 'utf8');
const sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256];
const header = Buffer.alloc(6 + sizes.length * 16);
header.writeUInt16LE(1, 2);
header.writeUInt16LE(sizes.length, 4);
let offset = header.length;
const images = sizes.map((size, index) => {
    const image = new Resvg(svg, { fitTo: { mode: 'width', value: size } }).render();
    const png = image.asPng();
    if (size === 64) fs.writeFileSync(at('prospicio.rgba'), image.pixels);
    const pos = 6 + 16 * index;
    header[pos] = header[pos + 1] = size % 256;
    header.writeUInt16LE(1, pos + 4);
    header.writeUInt16LE(32, pos + 6);
    header.writeUInt32LE(png.length, pos + 8);
    header.writeUInt32LE(offset, pos + 12);
    offset += png.length;
    return png;
});
fs.writeFileSync(at('prospicio.ico'), Buffer.concat([header, ...images]));

// GitHub mostra un SVG autonomo: il disegno dell'icona viene incorporato nel banner.
if (fs.existsSync(at('hero.svg'))) {
    const hero = fs.readFileSync(at('hero.svg'), 'utf8');
    const body = svg.split('</title>')[1].split('</svg>')[0].trim();
    const marker = /<!-- icona -->[\s\S]*?<!-- \/icona -->/;
    if (!marker.test(hero)) throw Error('Sezione icona assente nel banner');
    fs.writeFileSync(at('hero.svg'), hero.replace(marker, () => `<!-- icona -->\n  ${body}\n  <!-- /icona -->`));
}
