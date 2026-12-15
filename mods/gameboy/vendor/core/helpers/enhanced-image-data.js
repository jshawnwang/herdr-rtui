// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/helpers/enhanced-image-data.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
// herdr-rtui patch 0002 (see ../../patches/): upstream
// extends the DOM ImageData class, which QuickJS does not
// provide. Same shape the GPU uses: width, height, data
// (RGBA bytes), setPixel. Nothing else changes.
export class EnhancedImageData {
    constructor(width, height) {
        this.width = width;
        this.height = height;
        this.data = new Uint8ClampedArray(width * height * 4);
    }
    setPixel(x, y, red, green, blue, alpha = 255) {
        const pixelStart = (y * this.width * 4) + (x * 4);
        this.data[pixelStart] = red;
        this.data[pixelStart + 1] = green;
        this.data[pixelStart + 2] = blue;
        this.data[pixelStart + 3] = alpha;
    }
}
