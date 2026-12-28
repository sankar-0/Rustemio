// The torrent server gives every piece to whoever asks first and leaves it there, even when the picture is waiting for that
// very piece and others are many times faster. Here a piece that is waited for goes to a peer that will deliver it sooner, and
// the one it was taken from stays away from it for a while. Also, a slow peer is asked for a few blocks only: with a long
// queue it would sit on them for many seconds.
// New peers have a moment to show what they can do.
// The more peers there were, the less was asked of each: five blocks at a time from thirty peers on, so a peer across the sea
// that could send 5 MB a second sent 0.7. Now each is asked for what it sends in half a second.
// And files are marked as sparse before anything is written. The index of a film often lies at its very end, and Windows fills
// everything before the first write with zeros otherwise: 16 GB of them for a 16 GB film, during which nothing else gets done.
// node tools/patch-engine.js <server.js> [<where to>]
const fs = require('fs');
const [from, to = from] = process.argv.slice(2);
let s = fs.readFileSync(from, 'utf8');
const MARK = '/* rustemio: waited for */';
const put = (old, now) => {
  if (s.split(old).length !== 2) { console.error('server.js is not the known one: ' + old.slice(0, 60)); process.exit(1); }
  s = s.replace(old, () => now);
};
if (!s.includes(MARK)) {
  put('var maxRequests = getRequestsNumber();',
    MARK + ' var maxRequests = getRequestsNumber(), pace = wire.downloadSpeed(); pace < 1e5 && wire.downloaded && Date.now() - (wire._since || (wire._since = Date.now())) > 2500 && (maxRequests = Math.min(maxRequests, 4 + Math.ceil(pace / piece.BLOCK_SIZE)));');
}
const DEPTH = '/* rustemio: by speed */';
if (!s.includes(DEPTH)) {
  put('pace = wire.downloadSpeed(); pace < 1e5', 'pace = wire.downloadSpeed(), top = topSpeed(wire, pace); pace < 1e5');
  put('(maxRequests = Math.min(maxRequests, 4 + Math.ceil(pace / piece.BLOCK_SIZE)));',
    '(maxRequests = Math.min(maxRequests, 4 + Math.ceil(pace / piece.BLOCK_SIZE))), top >= 1e5 && (maxRequests = Math.max(maxRequests, Math.min(250, Math.ceil(.5 * top / piece.BLOCK_SIZE)))), top && waiting() && (maxRequests = Math.min(maxRequests, 5 + Math.ceil(.5 * top / piece.BLOCK_SIZE)));');
  put('delayupdatetick = _.debounce(onupdatetick, 500), onrequest =',
    `delayupdatetick = _.debounce(onupdatetick, 500), topSpeed = function(wire, pace) { ${DEPTH}
                var now = Date.now(), gone = wire.requests.length ? (now - (wire._topAt || now)) / 1e4 : 0;
                return wire._topAt = now, wire._top = Math.max(pace, (wire._top || 0) * Math.exp(-gone));
            }, waits = engine._waits = [], waitAt = 0, waitNow = !1, waiting = function() {
                var now = Date.now();
                if (now - waitAt < 20) return waitNow;
                waitAt = now;
                for (var i = waits.length - 1; i >= 0; i--) (!pieces[waits[i]] || !engine.selection.some((function(s) {
                    return s.from <= waits[i] && waits[i] <= s.to;
                }))) && waits.splice(i, 1);
                return waitNow = waits.length > 0;
            }, onrequest =`);
  put('for (var i = 0; i < (width || 1); i++) critical[piece + i] = !0;',
    `for (var i = 0; i < (width || 1); i++) critical[piece + i] = !0;
            var left = engine.pieces && engine.pieces[piece];
            if (!left) return;
            engine._waits.indexOf(piece) < 0 && engine._waits.push(piece);
            // Nobody works on it yet: the place in the film changed. What was asked for ahead of that makes room.
            left.buffered || (engine.reservations[piece] || []).some(Boolean) || wires.forEach((function(wire) {
                wire.requests.slice(2).filter((function(q) {
                    return !critical[Math.floor((q.piece * verificationLen + q.offset) / engine.torrent.pieceLength)];
                })).forEach((function(q) {
                    wire.cancel(q.piece, q.offset, q.length);
                }));
            }));`);
}
const SPARSE = '/* rustemio: sparse */';
if (!s.includes(SPARSE)) {
  put('fd = fd || fs.openSync(destPath, fs.existsSync(destPath) ? "r+" : "w+");\n            };',
    `fd = fd || fs.openSync(destPath, fs.existsSync(destPath) ? "r+" : "w+");
            }, ${SPARSE} marked = null, mark = function(cb) {
                if ("win32" !== process.platform || marked === destPath) return cb();
                marked = destPath;
                // Without it the file is written the usual way.
                try {
                    __webpack_require__(31).execFile(path.join(process.env.SystemRoot || "C:\\\\Windows", "System32", "fsutil.exe"), [ "sparse", "setflag", destPath ], {
                        windowsHide: !0,
                        timeout: 5e3
                    }, (function() {
                        cb();
                    }));
                } catch (e) {
                    cb();
                }
            };`);
  put('fs.write(fd, buf, bufOffset, bufLen, offset, cb);\n                },',
    `mark((function() {
                        try {
                            openFile(), fs.write(fd, buf, bufOffset, bufLen, offset, cb);
                        } catch (e) {
                            cb(e);
                        }
                    }));
                },`);
}
// Whoever asked for the first megabyte of a film had all of it fetched from then on. With several sources tried at once that
// filled the line with things nobody had asked for, and the first picture had to share with them: the better a film was
// shared, the longer it took. Only what is read is fetched now; the player reads on to the end by itself.
const ASKED = '/* rustemio: only what is read */';
if (!s.includes(ASKED)) {
  put('e.buffer || e.select(startPiece * ratio, (endPiece + 1) * ratio, !1);', ASKED);
  // The last piece of a torrent that fills it exactly was taken for an empty one, and reading never ended.
  put('(len = Math.min(len, (lastFile.length + lastFile.offset) % pieceLength));', '(len = (lastFile.length + lastFile.offset) % pieceLength || len);');
}
// Connecting to the people who share a film takes longer than fetching its beginning, so it is done ahead, without asking for
// any of the film: they are told of our interest at the greeting, and most let us in by the time it is needed. A new one is
// asked for six blocks from where the reading starts; it was one, from the far end. A torrent greeted with a few connections
// may have all of them once it is wanted.
const GREET = '/* rustemio: greet */';
if (!s.includes(GREET)) {
  put('engine.bitfield && wire.bitfield(engine.bitfield);', GREET + ' engine.bitfield && wire.bitfield(engine.bitfield), engine._asked || wire.interested();');
  put('engine.amInterested ? wire.interested() : wire.uninterested();', 'engine.amInterested || !engine._asked ? wire.interested() : wire.uninterested();');
  put('var sel;\n            return engine.selection.push(sel = {', 'var sel;\n            return engine._asked = !0, engine.selection.push(sel = {');
  put('if (!wire.requests.length) for (var i = engine.selection.length - 1; i >= 0; i--) for (var next = engine.selection[i], j = next.selectTo || next.to; j >= next.from + next.offset; j--) if',
    'if (wire.requests.length < 6) for (var i = 0; i < engine.selection.length; i++) for (var next = engine.selection[i], j = next.from + next.offset; j <= (next.selectTo || next.to); j++) if');
  put('if (e.swarm.resume(), e.options = options, isNew && options.peerSearch) {', `if (!isNew && options.connections > e.swarm.size) {
                e.swarm.size = options.connections;
                for (var more = 0; more < 60; more++) e.swarm._drain();
            }
            if (e.swarm.resume(), e.options = options, isNew && options.peerSearch) {`);
}
// Fonts and covers lie inside many MKV files, before the film, up to 50 MB of them, and players read all of it before they show
// anything. Asked for with "lite", they are passed off as empty space of the same length, which is jumped over.
const LITE = '/* rustemio: lite */';
if (!s.includes(LITE)) {
  put('void pump(handle.createReadStream(Object.assign(range, opts)), res)) : (res.setHeader("Content-Length", handle.length),',
    'void (u.query.lite && range.start < 8388608 ? pump(handle.createReadStream(Object.assign(range, opts)), lite(range.start), res) : pump(handle.createReadStream(Object.assign(range, opts)), res))) : (res.setHeader("Content-Length", handle.length),');
  put('    function parseFileMustInclude(list) {', `    ${LITE}
    function lite(at) {
        var held = Buffer.alloc(0), done = !1, FILES = Buffer.from([ 25, 65, 164, 105 ]);
        // The 16 bytes at the end wait for what follows: the mark may be cut in two.
        function look(b, end) {
            for (var i = -1; (i = b.indexOf(FILES, i + 1)) >= 0; ) {
                if (i + 12 > b.length && !end) break;
                var before = b.slice(Math.max(0, i - 7), i).toString("hex");
                // A line of the list of contents: "4DBB size 53AB 84 id".
                if (/4dbb[89ab].53ab84$/.test(before)) b[i - 6] = 236, b[i - 5] = 64, b[i - 4] = b[i - 4] & 127;
                else if (/4dbb40..53ab84$/.test(before)) b[i - 7] = 236, b[i - 6] = 32, b[i - 5] = 0; else if (i + 12 <= b.length && b[i + 4]) {
                    var n = Math.clz32(b[i + 4]) - 23, size = b[i + 4] & 255 >> n;
                    for (var k = 1; k < n; k++) size = 256 * size + b[i + 4 + k];
                    if (size < 65536 || size > 268435456) continue;
                    // One byte of name instead of four: the length takes the others, up to eight, and what is left over counts as contents.
                    var w = Math.min(8, n + 3), all = size + n + 3 - w;
                    b[i] = 236;
                    for (var k = w; k > 0; k--) b[i + k] = all % 256, all = Math.floor(all / 256);
                    b[i + 1] |= 1 << 8 - w, done = !0;
                    return b;
                }
            }
            return b;
        }
        return new (__webpack_require__(3).Transform)({
            transform: function(d, _, cb) {
                if (done) return cb(null, d);
                var b = look(Buffer.concat([ held, d ])), keep = done || at + b.length > 8388608 ? 0 : Math.min(16, b.length);
                keep || (done = !0), held = b.slice(b.length - keep), at += b.length - keep, cb(null, b.slice(0, b.length - keep));
            },
            flush: function(cb) {
                cb(null, held.length && !done ? look(held, !0) : held);
            }
        });
    }
    function parseFileMustInclude(list) {`);
}
if (from !== to || fs.readFileSync(to, 'utf8') !== s) fs.writeFileSync(to, s);
