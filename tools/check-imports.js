const fs=require('fs');const b=fs.readFileSync(process.argv[2]);const pe=b.readUInt32LE(60);const ns=b.readUInt16LE(pe+6),os=b.readUInt16LE(pe+20);const imp=b.readUInt32LE(pe+24+112+8);const S=[];for(let i=0;i<ns;i++){const o=pe+24+os+i*40;S.push([b.readUInt32LE(o+12),b.readUInt32LE(o+16),b.readUInt32LE(o+20)])}
const f=r=>{const s=S.find(s=>r>=s[0]&&r<s[0]+s[1]);return s?r-s[0]+s[2]:-1};const str=o=>b.toString('latin1',o,b.indexOf(0,o));
if(process.argv[3])console.log('at rva:',str(f(parseInt(process.argv[3],16))+2),str(f(parseInt(process.argv[3],16))));
// thunks in ILT region that sit past a table's terminator
let d=[];for(let o=f(imp);b.readUInt32LE(o+12);o+=20)d.push([b.readUInt32LE(o),str(f(b.readUInt32LE(o+12)))]);
d.sort((a,b)=>a[0]-b[0]);let end=Math.min(...(()=>{let v=[];for(let o=f(imp);b.readUInt32LE(o+12);o+=20)v.push(b.readUInt32LE(o+16));return v})());
d.forEach(([r,n],i)=>{const e=i+1<d.length?d[i+1][0]:end;let nul=false,lost=[];for(let t=r;t<e;t+=8){const v=b.readUInt32LE(f(t));if(!v)nul=true;else if(nul)lost.push(b[f(t)+7]&128?'#':str(f(v)+2))}if(lost.length)console.log('LOST',n,lost.length,lost.slice(0,12).join())});
