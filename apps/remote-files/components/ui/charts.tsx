// The two charts of the explorer, on recharts: where the bytes of a
// shared folder go, and what crossed the network day by day.
import { Bar, BarChart, Cell, Pie, PieChart, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";

type Slice = { name: string; value: number; fill: string };
type Day = { day: string; sent: number; received: number };

function size(bytes: number) {
  const units = ["o", "Ko", "Mo", "Go", "To"];
  let v = bytes, u = 0;
  while (v >= 1024 && u < units.length - 1) { v /= 1024; u++; }
  return u === 0 ? `${bytes} o` : `${v.toFixed(1).replace(".", ",")} ${units[u]}`;
}

const tip = { background: "#202020", border: "1px solid #2a2a2a", borderRadius: 10, color: "#f2f2f2", fontSize: 12 };

export function StoragePie({ data = [] as Slice[] }: { data?: Slice[] }) {
  return (
    <ResponsiveContainer width="100%" height={260}>
      <PieChart>
        <Pie data={data} dataKey="value" nameKey="name" innerRadius={72} outerRadius={112} paddingAngle={2} stroke="none" isAnimationActive={false}>
          {data.map((s) => <Cell key={s.name} fill={s.fill} />)}
        </Pie>
        <Tooltip contentStyle={tip} itemStyle={{ color: "#f2f2f2" }} formatter={(v: number) => size(v)} />
      </PieChart>
    </ResponsiveContainer>
  );
}

export function ActivityBars({ data = [] as Day[] }: { data?: Day[] }) {
  return (
    <ResponsiveContainer width="100%" height={240}>
      <BarChart data={data} barGap={2}>
        <XAxis dataKey="day" tick={{ fill: "#8c8c8c", fontSize: 11, fontFamily: "Inter" }} axisLine={false} tickLine={false} />
        <YAxis allowDecimals={false} tick={{ fill: "#5e5e5e", fontSize: 11, fontFamily: "Inter" }} axisLine={false} tickLine={false} width={28} />
        <Tooltip contentStyle={tip} cursor={{ fill: "#ffffff0d" }} />
        <Bar dataKey="sent" name="Envoyés" fill="#e5292f" radius={[4, 4, 0, 0]} isAnimationActive={false} />
        <Bar dataKey="received" name="Reçus" fill="#d9d9d9" radius={[4, 4, 0, 0]} isAnimationActive={false} />
      </BarChart>
    </ResponsiveContainer>
  );
}
