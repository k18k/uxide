import { FlashList } from '@shopify/flash-list';
import { Image } from 'expo-image';
import { useCallback, useRef, useState } from 'react';
import { StyleSheet, Text, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';

import { people, SECONDARY, STRIP, type Person } from '@/data';

function Row({ person, onLoad }: { person: Person; onLoad: () => void }) {
  return (
    <View style={styles.row}>
      <Image source={person.picture} style={styles.picture} onLoad={onLoad} />
      <View style={styles.texts}>
        <Text style={styles.name} numberOfLines={1}>
          {person.name}
        </Text>
        <Text style={styles.order}>{person.order}</Text>
      </View>
      <Text style={styles.amount}>{person.amount}</Text>
    </View>
  );
}

export default function People() {
  // When the first picture was on screen, for measure.py.
  const [ready, setReady] = useState('');
  const isLoaded = useRef(false);
  const onLoad = useCallback(() => {
    if (isLoaded.current) return;
    isLoaded.current = true;
    requestAnimationFrame(() => setReady(`Ready at ${Date.now()}`));
  }, []);

  return (
    <SafeAreaView style={styles.screen} edges={['top']}>
      <View style={styles.strip}>
        <Text style={styles.title}>1,000 orders</Text>
        <Text style={styles.ready}>{ready}</Text>
      </View>
      <FlashList
        // Room for the tab bar, which lies over the list on iOS.
        contentInsetAdjustmentBehavior="automatic"
        data={people}
        keyExtractor={(person) => String(person.id)}
        renderItem={({ item }) => <Row person={item} onLoad={onLoad} />}
      />
    </SafeAreaView>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1, backgroundColor: '#FFFFFF' },
  strip: { padding: 16, gap: 4, backgroundColor: STRIP },
  title: { fontSize: 22, fontWeight: 'bold', color: '#FFFFFF' },
  ready: { fontSize: 12, color: '#FFFFFF' },
  row: { height: 72, paddingHorizontal: 16, gap: 12, flexDirection: 'row', alignItems: 'center' },
  picture: { width: 48, height: 48, borderRadius: 24 },
  texts: { flex: 1, gap: 2 },
  name: { fontSize: 16, fontWeight: 'bold' },
  order: { fontSize: 14, color: SECONDARY },
  amount: { fontSize: 16 },
});
