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
  put('for (var min, r = reservations[index], minSpeed = 1 / 0, i = 0; i < r.length; i++) {',
    'for (var min, r = reservations[index], minSpeed = 1 / 0, maxDue = 0, i = 0; i < r.length; i++) {');
  put('otherSpeed >= SPEED_THRESHOLD || 2 * otherSpeed > speed || otherSpeed > minSpeed || (min = other, ',
    `(critical[index] ? ${MARK} (function() {
                                var due = other.requests.length / (otherSpeed || 1);
                                return due <= 2 * (wire.requests.length + 1) / speed || due <= maxDue || (maxDue = due, !1);
                            })() : otherSpeed >= SPEED_THRESHOLD || 2 * otherSpeed > speed || otherSpeed > minSpeed) || (min = other, `);
  put('if (!min) return !1;\n                    for (i = 0; i < r.length; i++) r[i] === min && (r[i] = null);',
    `if (!min) return !1;
                    if (critical[index]) {
                        // Remembered for every piece: with one only, two pieces could be passed back and forth without end.
                        // Taken back for good, so the blocks are free and the slow one is not kept busy with them.
                        (min._gave || (min._gave = {}))[index] = Date.now() + 2e3;
                        min.requests.filter((function(q) {
                            return Math.floor((q.piece * verificationLen + q.offset) / torrent.pieceLength) === index;
                        })).forEach((function(q) {
                            min.cancel(q.piece, q.offset, q.length);
                        }));
                        return !0;
                    }
                    for (i = 0; i < r.length; i++) r[i] === min && (r[i] = null);`);
  put('if (!pieces[index]) return !1;\n                var p = pieces[index], reservation = p.reserve();',
    'if (!pieces[index] || critical[index] && wire._gave && Date.now() < wire._gave[index]) return !1;\n                var p = pieces[index], reservation = p.reserve();');
  put('var maxRequests = getRequestsNumber();',
    'var maxRequests = getRequestsNumber(), pace = wire.downloadSpeed(); pace < 1e5 && wire.downloaded && Date.now() - (wire._since || (wire._since = Date.now())) > 2500 && (maxRequests = Math.min(maxRequests, 4 + Math.ceil(pace / piece.BLOCK_SIZE)));');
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
if (from !== to || fs.readFileSync(to, 'utf8') !== s) fs.writeFileSync(to, s);
