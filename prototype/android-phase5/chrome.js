// Preserve the reviewed screen compositions separately from app-wide chrome.
const reviewed = 'ACCACABAABAB';
picks = {...reviewed};
const shell = location.hash === '#chrome';
const switcher = document.createElement('button');
switcher.textContent = shell ? 'Original screen studies' : 'Compare app chrome';
switcher.onclick = () => { location.hash = shell ? '' : 'chrome'; location.reload(); };
$('header').append(switcher);
if (shell) {
  $('h1').textContent = 'Android / Shared chrome';
  $('header p').textContent = 'Your chosen content, held constant. Compare navigation and spacing across screens.';
  variants.splice(0,3,'1 · Stone frame','2 · Paper edge','3 · Compact rail');
  desc.splice(0,3,'56 dp stone toolbar · 20 dp margins · 8 dp corners · stacked labels','Continuous paper · 20 dp margins · 12 dp corners · tinted active tab','48 dp toolbar · 16 dp margins · 4 dp corners · inline labels');
  const style = document.createElement('style');
  style.textContent = `article>button,.choice #copy,output{display:none}article>p{margin-bottom:14px}
    .phone .bar{height:56px;border-bottom:1px solid var(--line);padding:0 20px}.phone .body{padding:18px 20px;background:var(--paper)}
    .phone .foot div{display:grid;place-items:center;gap:3px;min-height:48px;padding:2px 8px;background:none}.phone .foot svg{margin:0}.phone .foot{padding:7px 0 16px}
    .phone :is(.bar,.status,.foot){background:var(--chrome)}.phone :is(.search,.box,.cta){border-radius:8px}
    .s2 .phone :is(.bar,.status,.foot){background:var(--paper);border:none}.s2 .foot .active{background:var(--wash);border-radius:16px}.s2 .phone :is(.search,.box,.cta){border-radius:12px}
    .s3 .phone .bar{height:48px;padding:0 16px}.s3 .phone .body{padding:12px 16px}.s3 .phone :is(.search,.box,.cta){border-radius:4px}.s3 .phone .foot div{display:flex;gap:5px}.s3 .phone .foot{padding:0 0 10px}.s3 .foot .active{border-top:2px solid var(--green)}.phone .tools{gap:24px}.phone .prose{font:18px/1.61 Georgia}`;
  document.head.append(style);
  const render = draw;
  draw = () => {
    render();
    const variant = n === 5 ? 'c' : reviewed[n].toLowerCase();
    document.querySelectorAll('article').forEach((article,i) => {
      article.className = `${variant} s${i+1}`;
      const content = article.querySelector('.body');
      content.innerHTML = body('abc'.indexOf(variant));
      if (n === 1) {
        const heading = content.querySelector('.tag');
        content.prepend(heading, heading.nextElementSibling);
      } else if (n === 4) {
        content.querySelector('.box').remove();
        content.querySelector('.row').remove();
        content.insertAdjacentHTML('afterend', cta('Capture a thought'));
      } else if (n === 5) {
        content.querySelector('.search').outerHTML = `<div class="quote">Why DNS changes take time${p('Networking · Revision 4 · ¶ 3')}</div>`;
      }
      const bar = article.querySelector('.bar');
      const root = [0,1,7,8].includes(n);
      const title = n < 2 ? brand('wordmark') : (root ? names[n] : icon('back')+'　'+(n<7?'Library':n===9?'Inbox':'Settings'));
      bar.innerHTML = title+`<div class=tools>${n===4?'Aa':''}${[1,2,4,8].includes(n)?icon('search'):''}${root?icon('settings'):''}</div>`;
      if (!root) article.querySelector('.foot')?.remove();
    });
  };
  variants[2] += ' · Selected';
  n = 1;
}
draw();
