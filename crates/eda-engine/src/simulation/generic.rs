//! Editable, illustrative approximations. Never silently assign these to a manufacturer part.
use super::*;
pub struct Template {
    pub name: &'static str,
    pub note: &'static str,
    pub defaults: &'static [(&'static str, f64)],
    pub body: &'static str,
}
impl Template {
    pub fn asset(&self, values: &[f64]) -> Result<spice::SpiceAsset> {
        ensure!(
            values.len() == self.defaults.len() && values.iter().all(|v| v.is_finite() && *v > 0.),
            "Use positive SI values"
        );
        if matches!(self.name, "Relay NO" | "Schmitt buffer") {
            let i = if self.name == "Relay NO" { 2 } else { 0 };
            ensure!(
                values[i] > values[i + 1],
                "Rising threshold must exceed falling threshold"
            );
        }
        let mut s = format!("* Copperfold generic {}. {}\n", self.name, self.note);
        for ((key, _), v) in self.defaults.iter().zip(values) {
            s += &format!(".param {key}={v:e}\n");
        }
        s += self.body;
        Ok(spice::discover(&format!("Generic {}.lib", self.name), &s)?.remove(0))
    }
}
macro_rules! device {
 ($name:literal,$note:literal,[$($key:literal:$val:expr),*],$body:literal)=>{Template{name:$name,note:$note,defaults:&[$(($key,$val)),*],body:$body}}
}
pub const LIBRARY: &[Template] = &[
    device!("Darlington sink","Threshold switch with input resistance and flyback clamp. Ron approximates saturation.",["Rin":2700.,"Ron":10.,"Vth":1.5],".subckt SINK IN OUT GND COM
Rin IN GND {Rin}
S1 OUT GND IN GND ON
D1 OUT COM CLAMP
.model ON SW(Ron={Ron} Roff=1G VT={Vth} VH=0.1)
.model CLAMP D(IS=1n RS=1)
.ends"),
    device!("Relay NO","RL coil, hysteretic pickup and release with a first order mechanical lag. No bounce.",["Ohms":63.,"Henry":0.1,"Pickup":3.5,"Release":0.8,"Lag":0.003,"Contact":0.1],".subckt RELAY PLUS MINUS COMMON NO
R1 PLUS WIND {Ohms}
L1 WIND MINUS {Henry}
E1 DRIVE MINUS PLUS WIND 1
R2 DRIVE ARM 1K
C1 ARM MINUS {Lag/1000}
S1 COMMON NO ARM MINUS CONTACT
.model CONTACT SW(Ron={Contact} Roff=1G VT={(Pickup+Release)/2} VH={(Pickup-Release)/2})
.ends"),
    device!("Load","External resistive load connected at a header.",["Ohms":240.],".subckt LOAD PLUS MINUS
R1 PLUS MINUS {Ohms}
.ends"),
    device!("Analog switch","Finite on and off resistance.",["Ron":1.,"Roff":1e9,"Vth":1.5],".subckt SWITCH A B CTRL REF
S1 A B CTRL REF CONTACT
.model CONTACT SW(Ron={Ron} Roff={Roff} VT={Vth} VH=0.01)
.ends"),
    device!("Optocoupler","LED with constant current transfer ratio. No saturation or storage.",["Ratio":0.5],".subckt OPTO A K C E
D1 A S LED
Rs S K 1
G1 C E S K {Ratio}
.model LED D(IS=2p N=2)
.ends"),
    device!("Optotriac approximation","Bilateral LED current threshold switch. No latching, holding current or zero crossing behavior.",["Amps":0.005,"Ron":10.],".subckt OPTOSW A K MT1 MT2
D1 A S LED
V1 S K 0
W1 MT1 MT2 V1 TRIP
.model LED D(IS=2p N=2)
.model TRIP CSW(Ron={Ron} Roff=1G IT={Amps} IH=0.0001)
.ends"),
    device!("Op amp","Finite gain with smooth symmetric output limiting. No supply current or bandwidth limit.",["Gain":1e5,"Swing":12.,"Rout":10.],".subckt AMP PLUS MINUS OUT REF
R1 PLUS MINUS 100MEG
B1 N REF V={Swing}*tanh(V(PLUS,MINUS)*{Gain/Swing})
R2 N OUT {Rout}
.ends"),
    device!("Comparator","Push pull output with smooth transition.",["High":3.3,"Gain":1000.],".subckt CMP PLUS MINUS OUT REF
R1 PLUS MINUS 100MEG
B1 OUT REF V={High/2}*(1+tanh(V(PLUS,MINUS)*{Gain}))
.ends"),
    device!("Linear regulator","Dropout limited voltage follower. No input current or thermal model.",["Volts":3.3,"Dropout":0.5,"Rout":0.05],".subckt REG IN OUT REF
B1 N REF V=max(0,min({Volts},V(IN,REF)-{Dropout}))
R1 N OUT {Rout}
.ends"),
    device!("Transformer","Ideal voltage ratio and reflected current with 1 Gohm leakage reference.",["Ratio":2.],".subckt XFMR P N S T
E1 X T P N {Ratio}
R1 X S 0.001
G1 P N X S {Ratio*1000}
R2 N T 1G
.ends"),
    device!("NMOS","Three-terminal Level 1 switch with body tied to source. Default geometry.",["Vth":1.5,"Kp":0.1],".subckt MOS D G S
M1 D G S S CH
.model CH NMOS(LEVEL=1 VTO={Vth} KP={Kp})
.ends"),
    device!("PMOS","Three-terminal Level 1 switch with body tied to source. Default geometry.",["Vth":1.5,"Kp":0.1],".subckt MOS D G S
M1 D G S S CH
.model CH PMOS(LEVEL=1 VTO={-Vth} KP={Kp})
.ends"),
    device!("Buffer","Smooth logic transition, RC output, ideal supply sensing. No input clamps or supply loading.",["Threshold":1.65,"Slope":20.,"Rout":25.,"Cap":1e-11],".subckt Buffer A Y VCC REF
B1 N REF V=0.5*V(VCC,REF)*(1+tanh((V(A,REF)-{Threshold})*{Slope}))
R1 N Y {Rout}
C1 Y REF {Cap}
.ends"),
    device!("Inverter","Smooth logic transition, RC output, ideal supply sensing. No input clamps or supply loading.",["Threshold":1.65,"Slope":20.,"Rout":25.,"Cap":1e-11],".subckt Inverter A Y VCC REF
B1 N REF V=0.5*V(VCC,REF)*(1+-tanh((V(A,REF)-{Threshold})*{Slope}))
R1 N Y {Rout}
C1 Y REF {Cap}
.ends"),
    device!("AND","Smooth logic transition, RC output, ideal supply sensing. No input clamps or supply loading.",["Threshold":1.65,"Slope":20.,"Rout":25.,"Cap":1e-11],".subckt AND A B Y VCC REF
B1 N REF V=0.5*V(VCC,REF)*(1+min(tanh((V(A,REF)-{Threshold})*{Slope}),tanh((V(B,REF)-{Threshold})*{Slope})))
R1 N Y {Rout}
C1 Y REF {Cap}
.ends"),
    device!("NAND","Smooth logic transition, RC output, ideal supply sensing. No input clamps or supply loading.",["Threshold":1.65,"Slope":20.,"Rout":25.,"Cap":1e-11],".subckt NAND A B Y VCC REF
B1 N REF V=0.5*V(VCC,REF)*(1+-min(tanh((V(A,REF)-{Threshold})*{Slope}),tanh((V(B,REF)-{Threshold})*{Slope})))
R1 N Y {Rout}
C1 Y REF {Cap}
.ends"),
    device!("OR","Smooth logic transition, RC output, ideal supply sensing. No input clamps or supply loading.",["Threshold":1.65,"Slope":20.,"Rout":25.,"Cap":1e-11],".subckt OR A B Y VCC REF
B1 N REF V=0.5*V(VCC,REF)*(1+max(tanh((V(A,REF)-{Threshold})*{Slope}),tanh((V(B,REF)-{Threshold})*{Slope})))
R1 N Y {Rout}
C1 Y REF {Cap}
.ends"),
    device!("NOR","Smooth logic transition, RC output, ideal supply sensing. No input clamps or supply loading.",["Threshold":1.65,"Slope":20.,"Rout":25.,"Cap":1e-11],".subckt NOR A B Y VCC REF
B1 N REF V=0.5*V(VCC,REF)*(1+-max(tanh((V(A,REF)-{Threshold})*{Slope}),tanh((V(B,REF)-{Threshold})*{Slope})))
R1 N Y {Rout}
C1 Y REF {Cap}
.ends"),
    device!("XOR","Smooth logic transition, RC output, ideal supply sensing. No input clamps or supply loading.",["Threshold":1.65,"Slope":20.,"Rout":25.,"Cap":1e-11],".subckt XOR A B Y VCC REF
B1 N REF V=0.5*V(VCC,REF)*(1+-tanh((V(A,REF)-{Threshold})*{Slope})*tanh((V(B,REF)-{Threshold})*{Slope}))
R1 N Y {Rout}
C1 Y REF {Cap}
.ends"),
    device!("XNOR","Smooth logic transition, RC output, ideal supply sensing. No input clamps or supply loading.",["Threshold":1.65,"Slope":20.,"Rout":25.,"Cap":1e-11],".subckt XNOR A B Y VCC REF
B1 N REF V=0.5*V(VCC,REF)*(1+tanh((V(A,REF)-{Threshold})*{Slope})*tanh((V(B,REF)-{Threshold})*{Slope}))
R1 N Y {Rout}
C1 Y REF {Cap}
.ends"),
    device!("Schmitt buffer","Hysteretic input switch and finite output resistance. Illustrative thresholds, no supply current.",["Rising":3.,"Falling":1.5,"Rout":25.,"Cap":1e-11],".subckt SCHMITT A Y VCC REF
S1 VCC CTRL A REF TRIP
R1 CTRL REF 1MEG
E1 N REF CTRL REF 1
R2 N Y {Rout}
C1 Y REF {Cap}
.model TRIP SW(Ron=1 Roff=1T VT={(Rising+Falling)/2} VH={(Rising-Falling)/2})
.ends"),
];
