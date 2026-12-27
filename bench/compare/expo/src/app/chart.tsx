import { useState } from 'react';
import { ScrollView, StyleSheet, Text, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';
import Svg, { Line, Path, Rect, Text as Label } from 'react-native-svg';

import { months, sales, STRIP } from '@/data';

const HEIGHT = 200;

function LineChart({ width }: { width: number }) {
  const step = width / (sales.length - 1);
  const line = sales.map((sold, day) => `${day * step} ${HEIGHT * (1 - sold / 120)}`).join('L');
  return (
    <Svg width={width} height={HEIGHT} accessibilityLabel="Sold each day, rising">
      {[0, 1, 2, 3, 4].map((index) => (
        <Line key={index} x1={0} x2={width} y1={(HEIGHT * index) / 4} y2={(HEIGHT * index) / 4} stroke="#D4D4D4" />
      ))}
      <Path d={`M${line}L${width} ${HEIGHT}L0 ${HEIGHT}Z`} fill={STRIP} opacity={0.2} />
      <Path d={`M${line}`} stroke={STRIP} strokeWidth={2} fill="none" />
    </Svg>
  );
}

function BarChart({ width }: { width: number }) {
  const slot = width / months.length;
  return (
    <Svg width={width} height={HEIGHT} accessibilityLabel="Sold each month">
      {months.map(({ name, share }, index) => {
        const height = (HEIGHT - 20) * share;
        return (
          <Rect
            key={name}
            x={index * slot + 3}
            y={HEIGHT - 20 - height}
            width={slot - 6}
            height={height}
            rx={4}
            fill={STRIP}
          />
        );
      })}
      {months.map(({ name }, index) => (
        <Label key={name} x={(index + 0.5) * slot} y={HEIGHT - 4} fontSize={11} fill="#737373" textAnchor="middle">
          {name}
        </Label>
      ))}
    </Svg>
  );
}

export default function Chart() {
  const [width, setWidth] = useState(0);
  return (
    <SafeAreaView style={styles.screen} edges={['top']}>
      <ScrollView contentContainerStyle={styles.content}>
        <Text style={styles.title}>Sold each day</Text>
        <View style={styles.chart} onLayout={(event) => setWidth(event.nativeEvent.layout.width)}>
          {width > 0 && <LineChart width={width} />}
        </View>
        <Text style={styles.title}>Sold each month</Text>
        <View style={styles.chart}>{width > 0 && <BarChart width={width} />}</View>
      </ScrollView>
    </SafeAreaView>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1, backgroundColor: '#FFFFFF' },
  content: { padding: 16, gap: 16 },
  title: { fontSize: 22, fontWeight: 'bold' },
  chart: { height: HEIGHT },
});
