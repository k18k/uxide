import { NativeTabs } from 'expo-router/native-tabs';
import { StatusBar } from 'expo-status-bar';

export default function Layout() {
  return (
    <NativeTabs>
      <StatusBar style="dark" />
      <NativeTabs.Trigger name="index">
        <NativeTabs.Trigger.Label>Orders</NativeTabs.Trigger.Label>
        <NativeTabs.Trigger.Icon sf="person" md="person" />
      </NativeTabs.Trigger>
      <NativeTabs.Trigger name="form">
        <NativeTabs.Trigger.Label>Form</NativeTabs.Trigger.Label>
        <NativeTabs.Trigger.Icon sf="pencil" md="edit" />
      </NativeTabs.Trigger>
      <NativeTabs.Trigger name="chart">
        <NativeTabs.Trigger.Label>Chart</NativeTabs.Trigger.Label>
        <NativeTabs.Trigger.Icon sf="heart" md="favorite" />
      </NativeTabs.Trigger>
    </NativeTabs>
  );
}
