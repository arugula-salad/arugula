// The single timeline consumed by the browser and renderer. Width is in level coordinates.
export const views = {
 idea:{level:1,cx:750,cy:400,width:1700},
 objective:{level:2,cx:800,cy:192,width:680},
 plan:{level:2,cx:800,cy:624,width:1740},
 work:{level:3,cx:800,cy:425,width:1900},
 pr:{level:4,cx:550,cy:352,width:1580},
 shipped:{level:5,cx:800,cy:500,width:2100},
 map:{level:0,cx:1200,cy:675,width:2850},
};
export const timeline = [
 {id:'A',from:0,to:2.8,hold:'idea',label:'The idea',still:'1-idea'},
 {id:'B',from:2.8,to:4.6,move:['idea','objective']},
 {id:'C',from:4.6,to:7.2,hold:'objective',label:'The objective',still:'2-objective'},
 {id:'D',from:7.2,to:8.4,move:['objective','plan']},
 {id:'E',from:8.4,to:10.8,hold:'plan',label:'The plan',still:'3-plan'},
 {id:'F',from:10.8,to:12.8,move:['plan','work']},
 {id:'G',from:12.8,to:15.8,hold:'work',label:'The work',still:'4-work'},
 {id:'H',from:15.8,to:17.6,move:['work','pr']},
 {id:'I',from:17.6,to:20.6,hold:'pr',label:'The PR',still:'5-pr'},
 {id:'J',from:20.6,to:22.6,move:['pr','shipped']},
 {id:'K',from:22.6,to:25.6,hold:'shipped',label:'Shipped',still:'6-shipped'},
 {id:'L',from:25.6,to:30.6,move:['shipped','map']},
 {id:'M',from:30.6,to:34,hold:'map',still:'7-end'},
];
export const duration = timeline.at(-1).to;
export const layers = [
 {w:2400,h:1350,parent:null,x:0,y:0,s:1},
 {w:1500,h:2000,parent:0,x:120,y:310,s:.19},
 {w:1600,h:910,parent:1,x:282,y:470,s:.315},
 {w:1600,h:850,parent:2,x:452,y:679,s:.205},
 {w:1100,h:704,parent:3,x:38,y:500,s:.345},
 {w:1600,h:1000,parent:4,x:42,y:488,s:.175},
];
