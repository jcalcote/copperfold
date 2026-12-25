//! Ordered electrical terminals correspond to physical pad numbers, never drawing order.
//! Header patterns on modules are explicitly breakout interfaces.
#[derive(Clone, Copy, Debug)]
pub struct Family {
    pub key: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub prefix: &'static str,
    pub default: &'static str,
    pub pins: &'static str,
    pub packages: &'static str,
    pub glyph: &'static str,
}
macro_rules! families {
 ($( $group:literal {$( $key:literal,$name:literal,$prefix:literal,$value:literal,$pins:literal,$pkg:literal,$glyph:literal; )*})*)=>{
 pub const ALL:&[Family]=&[$($(Family{group:$group,key:$key,name:$name,prefix:$prefix,default:$value,pins:$pins,packages:$pkg,glyph:$glyph},)*)*];
 }
}
families! {
"Passives"{
"r","Resistor","R","10k","1 2","0603 0402 0805 1206 1210 2010 2512 Axial7.62 Axial10.16 Axial15.24 Axial20.32","r";
"pot","Potentiometer","RV","10k","A W B","Row3 Row5x3","pot";
"trim","Trimmer potentiometer","RV","1k","A W B","Row3","pot";
"ntc","NTC thermistor","RT","10k","1 2","Radial5 0603 0805","ntc";
"ptc","PTC thermistor","RT","100","1 2","Radial5 1206","ptc";
"ldr","Photoresistor LDR","R","100k","1 2","Radial5 Radial2.54","ldr";
"network","Bussed resistor array","RN","10k","COM R1 R2 R3 R4 R5 R6 R7 R8","Row9","box";
"c","Capacitor","C","100nF","1 2","0603 0402 0805 1206 1210 1812 Radial2.54 Radial5 Radial7.5","cap";
"electro","Polarized electrolytic capacitor","C","100uF","+ -","Radial2.5 Radial5 Radial7.5 Radial10","polar";
"film","Film capacitor","C","1uF","1 2","Radial5 Radial7.5 Radial10 Radial15","cap";
"tantalum","Tantalum capacitor","C","10uF","+ -","Radial2.54 Radial5","polar";
"supercap","Supercapacitor","C","1F","+ -","Radial5 Radial10","polar";
"l","Inductor","L","10uH","1 2","0805 0603 1206 1210 1812 Axial10.16 Radial5","coil";
"core","Iron core inductor","L","1mH","1 2","Radial5 Radial10","core";
"bead","Ferrite bead","FB","600Ω @ 100MHz","1 2","0603 0805 1206 Axial7.62","bead";
"choke","Common mode choke","L","2x1mH","A1 B1 B2 A2","Grid4","xfmr";
"transformer","Transformer","T","1:1","P1 P2 S2 S1","Grid4","xfmr";
"xtal","Crystal","Y","16MHz","1 2","HC49","xtal";
"resonator","Ceramic resonator","Y","8MHz","IN GND OUT","Row3","box";
"osc","Clock oscillator","X","25MHz","EN GND OUT VCC","DIP14Osc","box";
}
"Diodes and protection"{
"d","Diode","D","Signal","K A","DO35 SOD323 SOD123 DO41 SMA","diode";
"rect","Rectifier diode","D","Rectifier","K A","DO41 SMA SMB","diode";
"schottky","Schottky diode","D","Schottky","K A","SOD123 SOD323 SMA DO41","schottky";
"zener","Zener diode","D","5.1V","K A","DO35 SOD123 SOD323","zener";
"tvs","TVS diode","D","12V","K A","SMA SMB","zener";
"tvsbi","Bidirectional TVS","D","24V","1 2","SMB SMA","tvs";
"varactor","Varactor diode","D","Varicap","K A","SOD323 SOD123","varactor";
"tunnel","Tunnel diode","D","Tunnel","K A","DO35","tunnel";
"bridge","Bridge rectifier","BR","Bridge","+ AC1 AC2 -","Row5x4","box";
"led","LED","D","Red","K A","0603 0805 1206 Radial2.54","led";
"rgb","RGB LED common cathode","D","RGB","R K G B","Row4","box";
"ir","Infrared LED","D","940nm","K A","Radial2.54 0805","led";
"photo","Photodiode","D","Photodiode","K A","Radial2.54","photo";
"fuse","Fuse","F","1A","1 2","1206 1812 Axial15.24 Axial20.32","fuse";
"poly","Resettable fuse","F","500mA","1 2","1812 1206 Radial5","fuse";
"mov","Varistor MOV","RV","275VAC","1 2","Radial5 Radial7.5 Radial10","mov";
"diac","DIAC","D","DIAC","A1 A2","DO35","tvs";
}
"Transistors and isolation"{
"npn","NPN transistor","Q","NPN","B E C","SOT23 Inline3","npn";
"pnp","PNP transistor","Q","PNP","B E C","SOT23 Inline3","pnp";
"npne","NPN transistor EBC","Q","NPN","E B C","Inline3","npn";
"pnpe","PNP transistor EBC","Q","PNP","E B C","Inline3","pnp";
"nmos","N-channel MOSFET","Q","NMOS","G S D","SOT23","nmos";
"pmos","P-channel MOSFET","Q","PMOS","G S D","SOT23","pmos";
"nmos-power","Power NMOS","Q","NMOS","G D S","TO220","nmos";
"pmos-power","Power PMOS","Q","PMOS","G D S","TO220","pmos";
"njfet","N-channel JFET","Q","NJFET","G S D","SOT23 Inline3","njfet";
"pjfet","P-channel JFET","Q","PJFET","G S D","SOT23 Inline3","pjfet";
"scr","Thyristor SCR","Q","SCR","K A G","TO220","box";
"triac","TRIAC","Q","TRIAC","MT1 MT2 G","TO220","triac";
"phototransistor","Phototransistor","Q","Phototransistor","E C","Radial2.54","photo";
"opto","Optocoupler transistor","U","Opto","A K E C","DIP4","opto";
"optotriac","Optotriac","U","Optotriac","A K NC NC MT1 MT2","DIP6","box";
}
"Analog and power"{
"qfn","Generic QFN IC","U","QFN","*","QFN16","box";
"555","555 timer","U","NE555","GND TRIG OUT RESET CTRL THR DIS VCC","DIP8 SOIC8","box";
"opamp","Operational amplifier","U","Op amp","NC IN- IN+ V- NC OUT V+ NC","DIP8 SOIC8","amp";
"dualamp","Dual operational amplifier","U","LM358","OUT1 IN1- IN1+ V- IN2+ IN2- OUT2 V+","DIP8 SOIC8","box";
"quadamp","Quad operational amplifier","U","LM324","OUT1 IN1- IN1+ V+ IN2+ IN2- OUT2 OUT3 IN3- IN3+ V- IN4+ IN4- OUT4","DIP14 SOIC14","box";
"comparator","Dual comparator","U","LM393","OUT1 IN1- IN1+ GND IN2+ IN2- OUT2 VCC","DIP8 SOIC8","box";
"reg","Positive voltage regulator","U","7805","IN GND OUT","TO220","reg";
"negreg","Negative voltage regulator","U","7905","GND IN OUT","TO220","reg";
"adjreg","Adjustable regulator","U","LM317","ADJ OUT IN","TO220","reg";
"battery","Battery","BT","9V","+ -","Radial5 Row2","battery";
"cell","Cell","BT","1.5V","+ -","Radial2.54 Row2","cell";
"dc","DC voltage source terminals","V","5V","+ -","Row2 Terminal2","voltage";
"current","Current source terminals","I","1mA","+ -","Row2 Terminal2","current";
"ac","AC source terminals","V","1V","+ -","Row2 Terminal2","ac";
}
"Logic"{
"and","AND gate","U","1G08","A B GND Y VCC","SOT23-5","and";
"nand","NAND gate","U","1G00","A B GND Y VCC","SOT23-5","nand";
"or","OR gate","U","1G32","A B GND Y VCC","SOT23-5","or";
"nor","NOR gate","U","1G02","A B GND Y VCC","SOT23-5","nor";
"xor","XOR gate","U","1G86","A B GND Y VCC","SOT23-5","xor";
"xnor","XNOR gate","U","XNOR","A B GND Y VCC","SOT23-5","xnor";
"not","Inverter NOT","U","1G04","NC A GND Y VCC","SOT23-5","not";
"buffer","Buffer","U","1G34","NC A GND Y VCC","SOT23-5","buffer";
"tri","Tri-state buffer","U","1G125","OE A GND Y VCC","SOT23-5","tri";
"schmitt","Schmitt inverter","U","1G14","NC A GND Y VCC","SOT23-5","schmitt";
"hc00","Quad NAND","U","74HC00","1A 1B 1Y 2A 2B 2Y GND 3Y 3A 3B 4Y 4A 4B VCC","DIP14 SOIC14","box";
"hc74","Dual D flip-flop","U","74HC74","CLR1 D1 CLK1 PRE1 Q1 /Q1 GND /Q2 Q2 PRE2 CLK2 D2 CLR2 VCC","DIP14 SOIC14","box";
}
"Switches and relays"{
"spst","SPST switch","SW","SPST","1 2","Radial5 Row2","switch";
"push","Push button NO","SW","Push","1 2","Radial5 Row2","button";
"spdt","SPDT switch","SW","SPDT","A COM B","Row3 Row5x3","spdt";
"dpdt","DPDT switch","SW","DPDT","A1 COM1 B1 A2 COM2 B2","Grid6","dpdt";
"dip4","DIP switch 4","SW","DIP-4","A1 A2 A3 A4 B4 B3 B2 B1","DIP8","dip4";
"relay","SPST NO relay module","K","5V relay","COIL+ COIL- COM NO","Row5x4","relay";
"relay5","SPDT relay module","K","12V relay","COIL+ COIL- COM NO NC1","Row5x5","relay";
"relay8","DPDT relay module","K","DPDT relay","COIL+ COIL- A1 COM1 B1 A2 COM2 B2","DIP8","relay8";
}
"Connectors and audio"{
"header","Pin header","J","Header","*","Row2 Row3 Row4 Row5 Row6 Row7 Row8 Row9 Row10 Row12 Row16 Row20","header";
"socket","Socket strip","J","Socket","*","Row2 Row3 Row4 Row5 Row6 Row8 Row10 Row12 Row16 Row20","socket";
"terminal","Screw terminal block","J","Terminal","*","Terminal2 Terminal3 Terminal4 Terminal5 Terminal6 Terminal8","header";
"jumper","Jumper","JP","Jumper","1 2","Row2 Radial5 Radial7.5","jumper";
"selector","Jumper selector","JP","Selector","A COM B","Row3","header";
"test","Test point","TP","Test","TP","TestPad TestHole","test";
"usb","USB 2.0 breakout","J","USB","VBUS D- D+ GND","Row4","header";
"barrel","DC barrel jack breakout","J","DC IN","+ -","Row2 Terminal2","header";
"mic","Microphone","MK","Mic","+ -","Radial2.54 Row2","mic";
"speaker","Speaker","LS","Speaker","+ -","Row2 Terminal2","speaker";
"buzzer","Buzzer","BZ","Buzzer","+ -","Radial7.5 Radial10","speaker";
"motor","DC motor terminals","M","Motor","+ -","Row2 Terminal2","motor";
}
}
