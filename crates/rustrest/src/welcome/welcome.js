// Halaman sambutan rustrest: tabel env + diagram jalur request.
{
const envs=[["APP_ENV","development"],["DATABASE_URL","wajib"],["MIGRATION_DATABASE_URL","= DATABASE_URL"],["RUN_MIGRATIONS","true di development"],["JWT_SECRET","wajib"],["JWT_TTL_MINUTES","60"],["CORS_ALLOWED_ORIGINS","kosong"],["RATE_LIMIT_PER_SECOND / _BURST","10 / 30"],["AUTH_RATE_LIMIT_PER_MINUTE / _BURST","10 / 5"],["UPLOAD_RATE_LIMIT_PER_MINUTE / _BURST","30 / 10"],["TRUSTED_PROXIES","127.0.0.1,::1"],["SUPERADMIN_EMAIL / _PASSWORD / _NAME","kosong"],["STORAGE_DRIVER","local"],["STORAGE_LOCAL_ROOT","./storage"],["STORAGE_PUBLIC_BASE_URL","/storage (local), wajib (s3)"],["S3_BUCKET / S3_REGION / S3_ENDPOINT","— / us-east-1 / —"],["UPLOAD_MAX_BYTES","10485760"],["UPLOAD_ALLOWED","images,documents"],["UPLOAD_IDLE_TIMEOUT_SECS","30"],["DOWNLOAD_URL_TTL_SECS","300"]];
document.getElementById("envs").innerHTML=envs.map(([k,v])=>`<tr><td data-l="Variabel"><code>${k}</code></td><td data-l="Default">${v}</td></tr>`).join("");

// kind: i = infrastruktur, f = framework, a = aplikasi
const st=[["Klien","SPA / mobile","i"],["Proxy TLS","Caddy / nginx","i"],["Request-ID","tracing + header","f"],["Keamanan","CSP, CORS","f"],["Rate limit","per IP","f"],["AuthUser","JWT → role DB","f"],["Guard RBAC","401 / 403","f"],["Handler","DTO tervalidasi","a"],["Service","aturan bisnis","a"],["Repo","query! dicek compile","a"],["PostgreSQL","+ storage","i"]];
const fig=document.getElementById("pipe");
const draw=()=>{
  const W=fig.clientWidth,n=st.length;
  // Sempit: jalur vertikal yang lebih tinggi. Mengubah tinggi memicu observer lagi.
  const want=W<860?"560px":"";
  if(fig.style.height!==want){fig.style.height=want;return;}
  const H=fig.clientHeight;
  const col=k=>k==="a"?"var(--rust)":k==="f"?"var(--steel)":"var(--bg)";
  let s="";
  if(W>=860){
    const m=56,y=H*0.5,step=(W-2*m)/(n-1),r=Math.min(18,step*0.22);
    const fx0=m+2*step-step/2,fx1=m+6*step+step/2,ax0=m+7*step-step/2,ax1=m+9*step+step/2;
    s+=`<rect x="${fx0}" y="${y-70}" width="${fx1-fx0}" height="140" rx="12" class="zone-f"/>`;
    s+=`<rect x="${ax0}" y="${y-70}" width="${ax1-ax0}" height="140" rx="12" class="zone-a"/>`;
    s+=`<text x="${fx0+12}" y="${y-80}" font-size="14" font-weight="700" fill="var(--steel)">rustrest</text>`;
    s+=`<text x="${ax0+12}" y="${y-80}" font-size="14" font-weight="700" fill="var(--rust)">kodemu</text>`;
    s+=`<line x1="${m}" y1="${y}" x2="${W-m}" y2="${y}" stroke="var(--ink)" stroke-width="5" stroke-linecap="round"/>`;
    s+=`<circle r="7" fill="var(--rust)"><animateMotion dur="5s" repeatCount="indefinite" path="M${m},${y} H${W-m}"/></circle>`;
    st.forEach(([t,d,k],i)=>{
      const x=m+i*step,up=i%2===0,ty=up?y-r-38:y+r+30;
      s+=`<circle cx="${x}" cy="${y}" r="${r}" fill="${col(k)}" stroke="var(--ink)" stroke-width="${k==="i"?3:0}"/>`;
      s+=`<text x="${x}" y="${ty}" text-anchor="middle" font-size="14" font-weight="700" fill="var(--ink)">${t}</text>`;
      s+=`<text x="${x}" y="${ty+18}" text-anchor="middle" font-size="13" fill="var(--mute)">${d}</text>`;
    });
  }else{
    const m=24,x=28,step=(H-2*m)/(n-1),r=12;
    s+=`<line x1="${x}" y1="${m}" x2="${x}" y2="${H-m}" stroke="var(--ink)" stroke-width="4" stroke-linecap="round"/>`;
    st.forEach(([t,d,k],i)=>{
      const y=m+i*step;
      s+=`<circle cx="${x}" cy="${y}" r="${r}" fill="${col(k)}" stroke="var(--ink)" stroke-width="${k==="i"?3:0}"/>`;
      s+=`<text x="${x+26}" y="${y+5}" font-size="15" font-weight="700" fill="var(--ink)">${t}</text>`;
      s+=`<text x="${W-4}" y="${y+5}" text-anchor="end" font-size="13" fill="${k==="a"?"var(--rust)":"var(--mute)"}">${d}</text>`;
    });
  }
  fig.innerHTML=`<svg viewBox="0 0 ${W} ${H}" font-family="Schibsted Grotesk,system-ui,sans-serif">${s}</svg>`;
  if(matchMedia("(prefers-reduced-motion: reduce)").matches)fig.querySelectorAll("animateMotion").forEach(a=>a.remove());
};
const ro=new ResizeObserver(draw);ro.observe(fig);
}
