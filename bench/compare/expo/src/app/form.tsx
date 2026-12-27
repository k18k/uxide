import { useState } from 'react';
import { Button, ScrollView, StyleSheet, Switch, Text, TextInput, View } from 'react-native';
import { SafeAreaView } from 'react-native-safe-area-context';

import { SECONDARY, STRIP } from '@/data';

export default function Form() {
  const [name, setName] = useState('');
  const [email, setEmail] = useState('');
  const [note, setNote] = useState('');
  const [news, setNews] = useState(false);
  const [saved, setSaved] = useState('');

  return (
    <SafeAreaView style={styles.screen} edges={['top']}>
      <ScrollView contentContainerStyle={styles.content} automaticallyAdjustKeyboardInsets>
        <Text style={styles.title}>New order</Text>
        <TextInput style={styles.field} value={name} onChangeText={setName} placeholder="Name" autoComplete="name" />
        <TextInput
          style={styles.field}
          value={email}
          onChangeText={setEmail}
          placeholder="Email"
          keyboardType="email-address"
          autoComplete="email"
          autoCapitalize="none"
        />
        <TextInput style={styles.field} value={note} onChangeText={setNote} placeholder="Note" />
        <View style={styles.choice}>
          <Text style={styles.label}>Send me news</Text>
          <Switch value={news} onValueChange={setNews} accessibilityLabel="Send me news" />
        </View>
        <Button
          title="Save"
          color={STRIP}
          disabled={name === '' || !email.includes('@')}
          onPress={() => setSaved(`Saved for ${name}`)}
        />
        <Text style={styles.saved}>{saved}</Text>
      </ScrollView>
    </SafeAreaView>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1, backgroundColor: '#FFFFFF' },
  content: { padding: 16, gap: 16 },
  title: { fontSize: 22, fontWeight: 'bold' },
  field: { padding: 12, fontSize: 16, borderWidth: 1, borderColor: '#D4D4D4', borderRadius: 8 },
  choice: { flexDirection: 'row', alignItems: 'center' },
  label: { flex: 1, fontSize: 16 },
  saved: { color: SECONDARY },
});
