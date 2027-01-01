// The signs on the buttons.
const PATHS = {
  plus: 'M12 5v14M5 12h14', minus: 'M5 12h14', cross: 'M6.5 6.5l11 11M17.5 6.5l-11 11', undo: 'M8 5L4 9l4 4M4 9h10a5.5 5.5 0 0 1 0 11h-4', redo: 'M16 5l4 4-4 4M20 9H10a5.5 5.5 0 0 0 0 11h4',
  find: 'M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM15.5 15.5L20 20', print: 'M7 9V4h10v5M7 17H4.5v-7.5h15V17H17M7 14h10v6H7z', more: 'M5.5 12h.01M12 12h.01M18.5 12h.01',
  up: 'M6 15l6-6 6 6', down: 'M6 9l6 6 6-6', hand: 'M6 4l12 8.5-5.5 1L9.5 19z', light: 'M4 20h16M7 15l8.5-10 4 3.5L11 18H7z', under: 'M7 4v7a5 5 0 0 0 10 0V4M5 20h14', strike: 'M4 12h16M16 7c-.8-1.6-2.3-2.5-4.2-2.5-2.4 0-4 1.2-4 3.1M8 16.5c.8 1.8 2.3 3 4.4 3 2.5 0 4.2-1.300 4.200-3.300 0-.7-.2-1.300-.6-1.800',
  pen: 'M4 20l1-4.500L16.500 4l3.500 3.500L8.500 19z', line: 'M5 19L19 5', arrow: 'M5 19L19 5M10 5h9v9', square: 'M5 6h14v12H5z', circle: 'M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14z', note: 'M5 5h14v10h-7l-4 4v-4H5z',
  words: 'M5 7V5h14v2M12 5v14M9 19h6', text: 'M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M9 9h6M12 9v6', picture: 'M4 5h16v14H4zM4 16l5-4.500 3.500 2.500 3-2.500 4.500 4M9 9h.01', black: 'M4 9h16v6H4zM4 5h9M11 19h9', crop: 'M7 3v14h14M3 7h14v14',
  sign: 'M3 17c3-1 5-9 7.500-10 2-.8 1 5-1 9 2-4 4-5 4.500-3.500s-1 3.500.5 3.500S17 13 21 13M4 21h16', check: 'M5 12.500l4.500 4.500L19 7', date: 'M4 6h16v14H4zM4 10.500h16M8 3.500V8M16 3.500V8', turn: 'M19 12a7 7 0 1 1-2.500-5.400M19.500 3.500v4.500H15', bin: 'M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13',
  moon: 'M19 14.500A8 8 0 1 1 10 4.200a6.500 6.500 0 0 0 9 10.300zM17.500 4l.7 1.800 1.800.7-1.800.7-.7 1.800-.7-1.800-1.800-.7 1.800-.7z',
  twice: 'M8 8h12v12H8zM4 16V4h12', blank: 'M6 3.500h8l4 4v13H6zM14 3.500v4h4M12 11v6M9 14h6', join: 'M5 4h8v10H5zM11 14v6h8V10h-6', out: 'M12 15V4M8 8l4-4 4 4M5 13v7h14v-7', water: 'M12 4c3 4 5 6.500 5 9.500a5 5 0 0 1-10 0C7 10.500 9 8 12 4z', numbers: 'M9 4L7 20M17 4l-2 16M4.500 9h16M3.500 15h16',
  bold: 'M7 5h6a3.500 3.500 0 0 1 0 7H7zM7 12h7a3.500 3.500 0 0 1 0 7H7z', italic: 'M10 5h7M7 19h7M14 5l-4 14', left: 'M4 6h16M4 12h10M4 18h13', center: 'M4 6h16M7 12h10M5.500 18h13', right: 'M4 6h16M10 12h10M7 18h13', scan: 'M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M4 12h16', open: 'M3.500 18V6.500h6l2 2.500h9v9z', read: 'M12 6.500C10 5 7 4.500 4 5v13c3-.5 6 0 8 1.500 2-1.500 5-2 8-1.500V5c-3-.5-6 0-8 1.500zM12 6.500v13',
};
export const sign = (name) => {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  s.setAttribute('viewBox', '0 0 24 24');
  const p = document.createElementNS(s.namespaceURI, 'path');
  p.setAttribute('d', PATHS[name] ?? PATHS.more);
  s.append(p);
  return s;
};
