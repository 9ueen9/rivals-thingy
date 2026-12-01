'use strict';
const norm = p => String(p).replace(/\\/g, '/');
/** identity of a package: path without extension, lower case */
const keyOf = p => norm(p).replace(/\.(uasset|uexp|umap|ubulk)$/i, '').toLowerCase();
module.exports = { norm, keyOf };
